use crate::github::NO_GITHUB_TOKEN;
use crate::paths::{normalize_relative, resolve_read, PROJECT_FILE_NAME};
use crate::state::{ensure_project_file_excluded, project_root_from_file, AppState};
use crate::util::{ensure_dir, path_string, write_atomic, AppResult};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use url::Url;

const WINDOWS_CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_DIFF_BYTES: u64 = 1024 * 1024;
const MAX_OUTPUT_CHARS: usize = 4000;

// ---------------------------------------------------------------------------
// API types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Default)]
pub struct GitFileChange {
    pub path: String,
    pub orig_path: Option<String>,
    /// Cột X trong `git status --porcelain` (trạng thái đã stage).
    pub index_status: String,
    /// Cột Y (trạng thái trong working tree).
    pub worktree_status: String,
    pub staged: bool,
    pub unstaged: bool,
    pub untracked: bool,
    pub conflicted: bool,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct GitStatus {
    pub is_repo: bool,
    pub branch: Option<String>,
    pub detached: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub has_remote: bool,
    pub remote_url: Option<String>,
    pub remote_web_url: Option<String>,
    pub head_exists: bool,
    pub files: Vec<GitFileChange>,
    pub conflicts: usize,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct GitActionResult {
    pub output: String,
    pub status: GitStatus,
}

#[derive(Clone, Debug, Serialize)]
pub struct GitCommitResult {
    pub commit: String,
    pub output: String,
    pub status: GitStatus,
}

#[derive(Clone, Debug, Serialize)]
pub struct GitBranch {
    pub name: String,
    pub current: bool,
    pub upstream: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GitDiff {
    pub path: String,
    pub original: String,
    pub modified: String,
    pub binary: bool,
    pub existed_in_head: bool,
    pub exists_in_worktree: bool,
    pub note: Option<String>,
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

struct GitOutput {
    success: bool,
    stdout: String,
    stderr: String,
}

impl GitOutput {
    fn combined(&self) -> String {
        let mut text = String::new();
        let stdout = self.stdout.trim();
        let stderr = self.stderr.trim();
        if !stdout.is_empty() {
            text.push_str(stdout);
        }
        if !stderr.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(stderr);
        }
        text
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max).collect();
        out.push_str("…");
        out
    }
}

fn redact(text: &str, token: Option<&str>) -> String {
    match token {
        Some(token) if !token.is_empty() => text.replace(token, "***"),
        _ => text.to_string(),
    }
}

/// Chỉ chấp nhận remote HTTPS sạch (không nhúng username/password/token).
pub fn normalize_remote_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL repo không được để trống.".into());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("URL repo không được chứa khoảng trắng hoặc ký tự điều khiển.".into());
    }
    let parsed = Url::parse(trimmed).map_err(|e| format!("URL repo không hợp lệ: {}", e))?;
    if parsed.scheme() != "https" {
        return Err("Chỉ hỗ trợ remote HTTPS (https://github.com/...). Không dùng SSH hoặc HTTP.".into());
    }
    if parsed.host_str().unwrap_or("").is_empty() {
        return Err("URL repo thiếu tên miền.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Không nhúng token/mật khẩu vào URL repo. Ứng dụng tự xác thực bằng token đã lưu.".into());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("URL repo không được chứa query hoặc fragment.".into());
    }
    Ok(trimmed.to_string())
}

/// Chuyển URL remote GitHub thành URL web để mở repo.
pub fn remote_web_url(remote: &str) -> Option<String> {
    let remote = remote.trim();
    if let Ok(url) = Url::parse(remote) {
        if url.scheme() == "https" || url.scheme() == "http" {
            if let Some(host) = url.host_str() {
                if host.eq_ignore_ascii_case("github.com") {
                    let path = url.path().trim_end_matches('/').trim_end_matches(".git");
                    if path.matches('/').count() == 2 {
                        return Some(format!("https://github.com{}", path));
                    }
                }
            }
        }
    }
    if let Some(rest) = remote.strip_prefix("git@github.com:") {
        let path = rest.trim_end_matches('/').trim_end_matches(".git");
        if path.matches('/').count() == 1 {
            return Some(format!("https://github.com/{}", path));
        }
    }
    None
}

pub fn validate_branch_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Tên nhánh không được để trống.".into());
    }
    if name.len() > 120 {
        return Err("Tên nhánh quá dài (tối đa 120 ký tự).".into());
    }
    if name == "@"
        || name.starts_with('-')
        || name.starts_with('/')
        || name.ends_with('/')
        || name.ends_with('.')
        || name.ends_with(".lock")
        || name.contains("..")
        || name.contains("@{")
        || name.contains("//")
    {
        return Err("Tên nhánh không hợp lệ theo quy tắc Git.".into());
    }
    if name.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\' | '"' | '<' | '>' | '|')
    }) {
        return Err("Tên nhánh chứa ký tự không được phép.".into());
    }
    for part in name.split('/') {
        if part.is_empty() || part.starts_with('.') || part.ends_with(".lock") || part.ends_with('.') {
            return Err("Tên nhánh có thành phần không hợp lệ.".into());
        }
    }
    Ok(name.to_string())
}

/// Phân tích `git status --porcelain=v1 -b -z`.
pub fn parse_git_status(text: &str) -> GitStatus {
    let mut status = GitStatus::default();
    let mut tokens = text.split('\0').peekable();
    if let Some(first) = tokens.peek() {
        if first.starts_with("## ") {
            let header = tokens.next().unwrap();
            parse_branch_header(&header[3..], &mut status);
        }
    }
    while let Some(entry) = tokens.next() {
        if entry.is_empty() {
            continue;
        }
        if entry.starts_with("## ") {
            parse_branch_header(&entry[3..], &mut status);
            continue;
        }
        let bytes = entry.as_bytes();
        if bytes.len() < 3 {
            continue;
        }
        let index_status = entry[0..1].to_string();
        let worktree_status = entry[1..2].to_string();
        let mut path = entry[3..].to_string();
        let mut orig_path = None;
        if matches!(index_status.as_str(), "R" | "C") || matches!(worktree_status.as_str(), "R" | "C") {
            if let Some(orig) = tokens.next() {
                if !orig.is_empty() {
                    orig_path = Some(orig.to_string());
                }
            }
        }
        if path.is_empty() {
            continue;
        }
        if path.starts_with('"') && path.ends_with('"') && path.len() >= 2 {
            path = path[1..path.len() - 1].to_string();
        }
        let xy = format!("{}{}", index_status, worktree_status);
        let untracked = xy == "??";
        let ignored = xy == "!!";
        if ignored {
            continue;
        }
        let conflicted = matches!(
            xy.as_str(),
            "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU"
        );
        let staged = !untracked && index_status != " " && index_status != "?";
        let unstaged = !untracked && worktree_status != " " && worktree_status != "?";
        status.files.push(GitFileChange {
            path,
            orig_path,
            index_status,
            worktree_status,
            staged,
            unstaged,
            untracked,
            conflicted,
        });
    }
    status.conflicts = status.files.iter().filter(|f| f.conflicted).count();
    status
}

fn parse_branch_header(header: &str, status: &mut GitStatus) {
    let header = header.trim();
    if header.starts_with("HEAD (no branch)") || header == "HEAD" {
        status.detached = true;
        return;
    }
    let header = header
        .strip_prefix("No commits yet on ")
        .or_else(|| header.strip_prefix("Initial commit on "))
        .unwrap_or(header);
    // Tách phần " [ahead 1, behind 2]" nếu có.
    let (main_part, tracking) = match header.rfind(" [") {
        Some(index) if header.ends_with(']') => {
            (&header[..index], Some(&header[index + 2..header.len() - 1]))
        }
        _ => (header, None),
    };
    let (branch, upstream) = match main_part.split_once("...") {
        Some((branch, upstream)) => (branch, Some(upstream)),
        None => (main_part, None),
    };
    let branch = branch.trim();
    if !branch.is_empty() {
        status.branch = Some(branch.to_string());
    }
    if let Some(upstream) = upstream {
        let upstream = upstream.trim();
        if !upstream.is_empty() && upstream != "[gone]" {
            status.upstream = Some(upstream.to_string());
        }
    }
    if let Some(info) = tracking {
        for part in info.split(',') {
            let part = part.trim();
            if let Some(value) = part.strip_prefix("ahead ") {
                status.ahead = value.trim().parse().unwrap_or(0);
            } else if let Some(value) = part.strip_prefix("behind ") {
                status.behind = value.trim().parse().unwrap_or(0);
            } else if part == "gone" {
                status.upstream = None;
            }
        }
    }
}

fn build_summary(status: &mut GitStatus) {
    let head = if status.detached {
        "HEAD tách rời".to_string()
    } else {
        status
            .branch
            .clone()
            .unwrap_or_else(|| "(chưa có nhánh)".to_string())
    };
    let mut parts = vec![head];
    if !status.files.is_empty() {
        parts.push(format!("{} thay đổi", status.files.len()));
    }
    if status.ahead > 0 {
        parts.push(format!("↑{}", status.ahead));
    }
    if status.behind > 0 {
        parts.push(format!("↓{}", status.behind));
    }
    status.summary = parts.join(" · ");
}

// ---------------------------------------------------------------------------
// Running git
// ---------------------------------------------------------------------------

fn askpass_script_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("bin").join("git-askpass.cmd")
}

fn ensure_askpass_script(app_data_dir: &Path) -> AppResult<PathBuf> {
    let path = askpass_script_path(app_data_dir);
    ensure_dir(path.parent().unwrap())?;
    let script = "@echo off\r\nsetlocal EnableExtensions EnableDelayedExpansion\r\nset \"PROMPT=%~1\"\r\necho !PROMPT! | findstr /I /C:\"Username\" >nul\r\nif not errorlevel 1 (\r\n  echo x-access-token\r\n) else (\r\n  echo !CPD_GIT_TOKEN!\r\n)\r\n";
    write_atomic(&path, script.as_bytes())?;
    Ok(path)
}

fn run_git(
    dir: &Path,
    app_data_dir: &Path,
    args: &[&str],
    token: Option<&str>,
    extra_config: &[(&str, &str)],
) -> AppResult<GitOutput> {
    let mut command = Command::new(crate::util::git_program());
    command.arg("-c").arg("core.quotepath=false");
    for (key, value) in extra_config {
        command.arg("-c").arg(format!("{}={}", key, value));
    }
    command.arg("-c").arg("credential.helper=");
    command.args(args);
    command.current_dir(dir);
    command.env("GIT_TERMINAL_PROMPT", "0");
    command.env("GIT_PAGER", "cat");
    command.env("GIT_EDITOR", "true");
    command.env("GIT_MERGE_AUTOEDIT", "no");
    command.env("GIT_OPTIONAL_LOCKS", "1");
    command.env_remove("GIT_ASKPASS");
    command.env_remove("SSH_ASKPASS");
    command.env_remove("CPD_GIT_TOKEN");
    if let Some(token) = token {
        let script = ensure_askpass_script(app_data_dir)?;
        command.env("GIT_ASKPASS", script);
        command.env("GIT_ASKPASS_REQUIRE", "force");
        command.env("CPD_GIT_TOKEN", token);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(WINDOWS_CREATE_NO_WINDOW);
    }
    let output = command.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "Không tìm thấy Git (git.exe). Hãy cài Git for Windows và đảm bảo git có trong PATH.".to_string()
        } else {
            format!("Không chạy được Git: {}", e)
        }
    })?;
    Ok(GitOutput {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    })
}

fn git_failure(prefix: &str, output: &GitOutput, token: Option<&str>) -> String {
    let text = redact(&output.combined(), token);
    let text = text.trim();
    if text.is_empty() {
        format!("{} (Git thoát với lỗi nhưng không in thông tin).", prefix)
    } else {
        format!("{}: {}", prefix, truncate_chars(text, MAX_OUTPUT_CHARS))
    }
}

/// Nhận diện lỗi xác thực GitHub để báo bằng tiếng Việt rõ ràng.
fn friendly_network_error(text: &str, token: Option<&str>) -> Option<String> {
    let redacted = redact(text, token);
    let lower = redacted.to_lowercase();
    if lower.contains("authentication failed")
        || lower.contains("invalid username or token")
        || lower.contains("invalid username or password")
        || lower.contains("could not read username")
        || lower.contains("could not read password")
        || lower.contains("support for password authentication was removed")
        || lower.contains("terminal prompts disabled")
        || lower.contains("the requested url returned error: 401")
        || lower.contains("the requested url returned error: 403")
    {
        return Some(
            "Xác thực GitHub thất bại. Token có thể đã hết hạn hoặc thiếu quyền (fine-grained token cần quyền Contents: Read and write với repo này). Hãy cập nhật token trong mục Tài khoản GitHub.".to_string(),
        );
    }
    if lower.contains("repository not found") || lower.contains("the requested url returned error: 404") {
        return Some(
            "Không tìm thấy repo trên GitHub hoặc token không có quyền truy cập repo này.".to_string(),
        );
    }
    if lower.contains("could not resolve host") || lower.contains("failed to connect") || lower.contains("unable to access") {
        return Some(format!(
            "Không kết nối được tới GitHub. Kiểm tra mạng/proxy rồi thử lại. Chi tiết: {}",
            truncate_chars(redacted.trim(), 500)
        ));
    }
    None
}

/// Push bị từ chối vì remote đi trước local.
const PREFERRED_LOCAL_NOTE: &str = "Hai bên cùng sửa, đã ưu tiên bản trên máy";

fn is_behind_rejection(text: &str) -> bool {
    text.contains("[rejected]") && (text.contains("(fetch first)") || text.contains("(non-fast-forward)"))
}

fn is_repo_root(root: &Path) -> bool {
    root.join(".git").exists()
}

impl AppState {
    fn require_repo(&self, project_id: &str) -> AppResult<crate::state::ProjectContext> {
        let ctx = self.project_context(project_id)?;
        if !is_repo_root(&ctx.root) {
            return Err("Dự án chưa phải repository Git. Hãy khởi tạo Git hoặc clone repo trước.".into());
        }
        Ok(ctx)
    }

    fn collect_status(&self, root: &Path) -> AppResult<GitStatus> {
        let output = run_git(
            root,
            &self.app_data_dir,
            &["status", "--porcelain=v1", "-b", "-z", "-uall"],
            None,
            &[],
        )?;
        if !output.success {
            return Err(git_failure("Không đọc được trạng thái Git", &output, None));
        }
        let mut status = parse_git_status(&output.stdout);
        status.is_repo = true;

        if let Ok(remote) = run_git(root, &self.app_data_dir, &["remote", "get-url", "origin"], None, &[]) {
            if remote.success {
                let url = remote.stdout.trim().to_string();
                if !url.is_empty() {
                    status.remote_web_url = remote_web_url(&url);
                    status.has_remote = true;
                    status.remote_url = Some(redact(&url, None));
                }
            }
        }
        if let Ok(head) = run_git(root, &self.app_data_dir, &["rev-parse", "--verify", "--quiet", "HEAD"], None, &[]) {
            status.head_exists = head.success;
        }
        build_summary(&mut status);
        Ok(status)
    }

    fn action_result(&self, root: &Path, output: &GitOutput, token: Option<&str>) -> AppResult<GitActionResult> {
        let status = self.collect_status(root)?;
        let cleaned = redact(&truncate_chars(&output.combined(), MAX_OUTPUT_CHARS), token);
        Ok(GitActionResult {
            output: cleaned,
            status,
        })
    }

    /// Danh tính ghi vào commit: theo tài khoản GitHub đang dùng (đè cấu hình Git trên máy,
    /// không ghi vào config). Chưa có tài khoản thì giữ cấu hình Git, thiếu thì dùng mặc định.
    fn commit_identity(&self, root: &Path) -> AppResult<Vec<(&'static str, String)>> {
        let account = {
            let inner = self.lock_inner()?;
            inner
                .github
                .active_account_id
                .as_ref()
                .and_then(|id| inner.github.accounts.iter().find(|a| &a.id == id))
                .map(|a| a.identity())
        };
        if let Some((name, email)) = account {
            return Ok(vec![("user.name", name), ("user.email", email)]);
        }
        let mut configs = Vec::new();
        for (key, default) in [
            ("user.name", "Claude Project Desk"),
            ("user.email", "claude-project-desk@users.noreply.github.com"),
        ] {
            let current = run_git(root, &self.app_data_dir, &["config", key], None, &[])?;
            if current.stdout.trim().is_empty() {
                configs.push((key, default.to_string()));
            }
        }
        Ok(configs)
    }

    /// Cơ chế push kiểu git-day: luôn nối tiếp bản mới nhất trên GitHub, chỗ đụng nhau lấy bản
    /// trên máy. Khác git-day: giữ lịch sử local và vẫn gộp các thay đổi chỉ có trên GitHub.
    /// Trả về danh sách file cả hai bên cùng đổi.
    fn merge_preferring_local(&self, root: &Path, remote_branch: &str, token: Option<&str>) -> AppResult<Vec<String>> {
        let identity = self.commit_identity(root)?;
        let configs: Vec<(&str, &str)> = identity.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let git = |args: &[&str]| run_git(root, &self.app_data_dir, args, token, &configs);
        let names = |output: &GitOutput| -> Vec<String> {
            output.stdout.split('\0').map(str::trim).filter(|n| !n.is_empty()).map(String::from).collect()
        };

        let fetch = git(&["fetch", "origin", remote_branch])?;
        if !fetch.success {
            return Err(git_failure("Không tải được dữ liệu từ GitHub", &fetch, token));
        }
        let base = git(&["merge-base", "HEAD", "FETCH_HEAD"])?;
        let overlap: Vec<String> = if base.success {
            let base = base.stdout.trim().to_string();
            let ours = names(&git(&["diff", "--name-only", "-z", &base, "HEAD"])?);
            let theirs = names(&git(&["diff", "--name-only", "-z", &base, "FETCH_HEAD"])?);
            ours.into_iter().filter(|f| theirs.contains(f)).collect()
        } else {
            names(&git(&["diff", "--name-only", "-z", "--diff-filter=M", "HEAD", "FETCH_HEAD"])?)
        };

        let merge = git(&[
            "merge", "--no-ff", "--no-edit", "--no-autostash", "--allow-unrelated-histories",
            "-X", "ours", "FETCH_HEAD",
        ])?;
        if merge.success {
            return Ok(overlap);
        }
        if !root.join(".git").join("MERGE_HEAD").exists() {
            return Err(git_failure("Không gộp được với GitHub", &merge, token));
        }
        // Còn lại là kiểu sửa/xóa: giữ đúng trạng thái trên máy.
        let resolve = || -> AppResult<()> {
            for file in names(&git(&["diff", "--name-only", "-z", "--diff-filter=U"])?) {
                let done = if git(&["checkout", "--ours", "--", &file])?.success {
                    git(&["add", "--", &file])?
                } else {
                    git(&["rm", "-q", "-f", "--", &file])?
                };
                if !done.success {
                    return Err(git_failure("Không xử lý được file bị đụng", &done, token));
                }
            }
            let commit = git(&["commit", "--no-edit"])?;
            if !commit.success {
                return Err(git_failure("Không tạo được commit gộp", &commit, token));
            }
            Ok(())
        };
        if let Err(error) = resolve() {
            let _ = git(&["merge", "--abort"]);
            return Err(error);
        }
        Ok(overlap)
    }

    /// Kéo commit mới trên remote và đặt commit local lên trên (rebase).
    /// Nếu thất bại (vd. conflict) thì hủy rebase, source trở về như trước.
    fn sync_with_remote(&self, root: &Path, remote_branch: &str, token: Option<&str>) -> AppResult<GitOutput> {
        let identity = self.commit_identity(root)?;
        let configs: Vec<(&str, &str)> = identity.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let output = run_git(
            root,
            &self.app_data_dir,
            &["pull", "--rebase=merges", "--no-autostash", "origin", remote_branch],
            token,
            &configs,
        )?;
        if output.success {
            return Ok(output);
        }
        let git_dir = root.join(".git");
        if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
            let conflicts = run_git(root, &self.app_data_dir, &["diff", "--name-only", "--diff-filter=U"], None, &[])?;
            let files: Vec<&str> = conflicts.stdout.lines().collect();
            let abort = run_git(root, &self.app_data_dir, &["rebase", "--abort"], None, &[])?;
            if !abort.success {
                return Err(git_failure("Không hủy được rebase, hãy chạy 'git rebase --abort'", &abort, token));
            }
            if !files.is_empty() {
                return Err(format!(
                    "Không tự gộp được vì code trên GitHub và trên máy cùng sửa: {}. Source trên máy được giữ nguyên, chưa push. Cần xử lý conflict bằng tay (git pull --rebase).",
                    files.join(", ")
                ));
            }
        }
        if let Some(friendly) = friendly_network_error(&output.combined(), token) {
            return Err(friendly);
        }
        Err(git_failure("Tự đồng bộ với GitHub thất bại", &output, token))
    }

    pub fn git_status(&self, project_id: &str) -> AppResult<GitStatus> {
        let ctx = self.project_context(project_id)?;
        if !is_repo_root(&ctx.root) {
            // Kiểm tra xem có phải repo cha bao quanh không (không hỗ trợ): chỉ coi source là repo gốc.
            return Ok(GitStatus {
                summary: "Chưa khởi tạo Git".into(),
                ..Default::default()
            });
        }
        self.collect_status(&ctx.root)
    }

    pub fn git_init(&self, project_id: &str) -> AppResult<GitActionResult> {
        let ctx = self.project_context(project_id)?;
        if is_repo_root(&ctx.root) {
            ensure_project_file_excluded(&ctx.root, PROJECT_FILE_NAME)?;
            let status = self.collect_status(&ctx.root)?;
            return Ok(GitActionResult {
                output: "Repository Git đã tồn tại.".into(),
                status,
            });
        }
        let mut output = run_git(
            &ctx.root,
            &self.app_data_dir,
            &["init", "-b", "main"],
            None,
            &[],
        )?;
        if !output.success {
            // Git cũ không hỗ trợ `-b`: thử lại không có `-b`.
            output = run_git(&ctx.root, &self.app_data_dir, &["init"], None, &[])?;
        }
        if !output.success {
            return Err(git_failure("Không khởi tạo được Git", &output, None));
        }
        ensure_project_file_excluded(&ctx.root, PROJECT_FILE_NAME)?;
        ensure_gitignore_hint(&ctx.root)?;
        self.action_result(&ctx.root, &output, None)
    }

    pub fn git_clone(&self, project_id: &str, repo_url: &str) -> AppResult<GitActionResult> {
        let url = normalize_remote_url(repo_url)?;
        let ctx = self.project_context(project_id)?;
        if ctx.root.join(".git").exists() {
            return Err("Dự án đã có repository Git. Không thể clone đè lên.".into());
        }
        // Chỉ cho clone vào thư mục dự án trống (bỏ qua file project).
        if let Ok(entries) = std::fs::read_dir(&ctx.root) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.eq_ignore_ascii_case(PROJECT_FILE_NAME) || name.eq_ignore_ascii_case("Thumbs.db") {
                    continue;
                }
                return Err(format!(
                    "Thư mục dự án đang có '{}'. Chỉ clone được vào dự án mới/chưa có file nguồn (ngoài {}).",
                    name, PROJECT_FILE_NAME
                ));
            }
        } else {
            return Err("Không đọc được thư mục dự án.".into());
        }

        // Token là tùy chọn: repo công khai có thể clone ẩn danh; repo riêng tư cần token đã lưu.
        let token = self.active_github_token().ok();
        let clone_parent = self.app_data_dir.join("tmp");
        ensure_dir(&clone_parent)?;
        let tmp_dir = clone_parent.join(format!("clone-{}", crate::util::new_id()));
        let url_owned = url.clone();
        let output = run_git(
            &clone_parent,
            &self.app_data_dir,
            &["clone", "--origin", "origin", &url_owned, &path_string(&tmp_dir)],
            token.as_deref(),
            &[],
        );
        let output = match output {
            Ok(out) => out,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&tmp_dir);
                return Err(e);
            }
        };
        if !output.success {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            if let Some(friendly) = friendly_network_error(&output.combined(), token.as_deref()) {
                return Err(friendly);
            }
            return Err(git_failure("Clone repo thất bại", &output, token.as_deref()));
        }
        if let Err(e) = move_dir_contents(&tmp_dir, &ctx.root) {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err(format!("Clone xong nhưng không chuyển được file vào dự án: {}", e));
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
        ensure_project_file_excluded(&ctx.root, PROJECT_FILE_NAME)?;
        self.action_result(&ctx.root, &output, token.as_deref())
    }

    pub fn git_bind_remote(&self, project_id: &str, repo_url: &str) -> AppResult<GitActionResult> {
        let url = normalize_remote_url(repo_url)?;
        let ctx = self.require_repo(project_id)?;
        let existing = run_git(&ctx.root, &self.app_data_dir, &["remote", "get-url", "origin"], None, &[])?;
        let output = if existing.success {
            run_git(&ctx.root, &self.app_data_dir, &["remote", "set-url", "origin", &url], None, &[])?
        } else {
            run_git(&ctx.root, &self.app_data_dir, &["remote", "add", "origin", &url], None, &[])?
        };
        if !output.success {
            return Err(git_failure("Không gắn được remote 'origin'", &output, None));
        }
        ensure_project_file_excluded(&ctx.root, PROJECT_FILE_NAME)?;
        self.action_result(&ctx.root, &output, None)
    }

    pub fn git_create_branch(&self, project_id: &str, name: &str) -> AppResult<GitActionResult> {
        let name = validate_branch_name(name)?;
        let ctx = self.require_repo(project_id)?;
        let check = run_git(
            &ctx.root,
            &self.app_data_dir,
            &["check-ref-format", "--branch", &name],
            None,
            &[],
        )?;
        if !check.success {
            return Err("Tên nhánh không hợp lệ theo quy tắc Git.".into());
        }
        let output = run_git(&ctx.root, &self.app_data_dir, &["checkout", "-b", &name], None, &[])?;
        if !output.success {
            return Err(git_failure("Không tạo được nhánh", &output, None));
        }
        self.action_result(&ctx.root, &output, None)
    }

    pub fn git_checkout_branch(&self, project_id: &str, name: &str) -> AppResult<GitActionResult> {
        let name = validate_branch_name(name)?;
        let ctx = self.require_repo(project_id)?;
        let output = run_git(&ctx.root, &self.app_data_dir, &["checkout", &name], None, &[])?;
        if !output.success {
            return Err(git_failure("Không chuyển được nhánh", &output, None));
        }
        self.action_result(&ctx.root, &output, None)
    }

    pub fn git_branches(&self, project_id: &str) -> AppResult<Vec<GitBranch>> {
        let ctx = self.require_repo(project_id)?;
        let output = run_git(
            &ctx.root,
            &self.app_data_dir,
            &["for-each-ref", "--format=%(refname:short)%09%(HEAD)%09%(upstream:short)", "refs/heads"],
            None,
            &[],
        )?;
        if !output.success {
            return Err(git_failure("Không đọc được danh sách nhánh", &output, None));
        }
        let mut branches = Vec::new();
        for line in output.stdout.lines() {
            let mut parts = line.split('\t');
            let name = parts.next().unwrap_or("").trim();
            if name.is_empty() {
                continue;
            }
            let head = parts.next().unwrap_or("").trim();
            let upstream = parts.next().unwrap_or("").trim();
            branches.push(GitBranch {
                name: name.to_string(),
                current: head == "*",
                upstream: if upstream.is_empty() {
                    None
                } else {
                    Some(upstream.to_string())
                },
            });
        }
        Ok(branches)
    }

    pub fn git_commit(
        &self,
        project_id: &str,
        message: &str,
        stage_all: bool,
    ) -> AppResult<GitCommitResult> {
        let message = message.trim();
        if message.is_empty() {
            return Err("Nội dung commit không được để trống.".into());
        }
        if message.chars().count() > 5000 {
            return Err("Nội dung commit quá dài.".into());
        }
        let ctx = self.require_repo(project_id)?;
        ensure_project_file_excluded(&ctx.root, PROJECT_FILE_NAME)?;

        let mut combined_output = String::new();
        if stage_all {
            let add = run_git(&ctx.root, &self.app_data_dir, &["add", "-A"], None, &[])?;
            if !add.success {
                return Err(git_failure("Không stage được thay đổi", &add, None));
            }
        }
        let staged = run_git(&ctx.root, &self.app_data_dir, &["diff", "--cached", "--quiet"], None, &[])?;
        if staged.success {
            return Err("Không có thay đổi nào đã stage để commit.".into());
        }

        let identity = self.commit_identity(&ctx.root)?;
        let configs: Vec<(&str, &str)> = identity.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let commit = run_git(
            &ctx.root,
            &self.app_data_dir,
            &["commit", "-m", message],
            None,
            &configs,
        )?;
        if !commit.success {
            return Err(git_failure("Commit thất bại", &commit, None));
        }
        combined_output.push_str(commit.combined().trim());
        let hash = run_git(&ctx.root, &self.app_data_dir, &["rev-parse", "--short", "HEAD"], None, &[])?;
        let status = self.collect_status(&ctx.root)?;
        Ok(GitCommitResult {
            commit: hash.stdout.trim().to_string(),
            output: truncate_chars(&combined_output, MAX_OUTPUT_CHARS),
            status,
        })
    }

    pub fn git_pull(&self, project_id: &str) -> AppResult<GitActionResult> {
        let ctx = self.require_repo(project_id)?;
        let upstream = run_git(
            &ctx.root,
            &self.app_data_dir,
            &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
            None,
            &[],
        )?;
        if !upstream.success {
            return self.pull_without_upstream(&ctx.root);
        }
        let token = self.active_github_token().ok();
        let output = run_git(
            &ctx.root,
            &self.app_data_dir,
            &["pull", "--no-edit", "--no-rebase"],
            token.as_deref(),
            &self
                .commit_identity(&ctx.root)?
                .iter()
                .map(|(k, v)| (*k, v.as_str()))
                .collect::<Vec<_>>(),
        )?;
        if !output.success {
            if let Some(friendly) = friendly_network_error(&output.combined(), token.as_deref()) {
                return Err(friendly);
            }
            return Err(git_failure("Pull thất bại", &output, token.as_deref()));
        }
        self.action_result(&ctx.root, &output, token.as_deref())
    }

    /// Nhánh chưa có upstream: kéo nhánh cùng tên trên origin rồi tự liên kết.
    fn pull_without_upstream(&self, root: &Path) -> AppResult<GitActionResult> {
        let status = self.collect_status(root)?;
        let branch = match status.branch.clone() {
            Some(branch) if status.has_remote && status.head_exists && !status.detached => branch,
            _ => return Err("Chưa thể pull: cần có remote 'origin', một commit và đang ở một nhánh (chưa có upstream).".into()),
        };
        if status.files.iter().any(|f| !f.untracked) {
            return Err("Hãy commit các thay đổi đang dang dở rồi pull lại.".into());
        }
        let token = self.active_github_token().ok();
        let output = self.sync_with_remote(root, &branch, token.as_deref())?;
        let target = format!("--set-upstream-to=origin/{}", branch);
        let linked = run_git(root, &self.app_data_dir, &["branch", &target], None, &[])?;
        if !linked.success {
            return Err(git_failure("Đã pull nhưng không liên kết được upstream", &linked, None));
        }
        self.action_result(root, &output, token.as_deref())
    }

    /// Đồng bộ 1:1: GitHub giống hệt source trên máy (theo .gitignore), không force push,
    /// lịch sử cũ vẫn còn nên khôi phục được.
    pub fn git_push_mirror(&self, project_id: &str) -> AppResult<GitActionResult> {
        let ctx = self.project_context(project_id)?;
        let status = self.collect_status(&ctx.root)?;
        let branch = match status.branch.clone() {
            Some(branch) if status.has_remote && !status.detached => branch,
            _ => return Err("Cần có remote 'origin' và đang ở một nhánh.".into()),
        };
        if ctx.root.join(".git").join("MERGE_HEAD").exists() {
            return Err("Đang có một lần gộp dang dở, hãy xử lý trước.".into());
        }
        if !status.files.is_empty() || !status.head_exists {
            self.git_commit(project_id, "Đồng bộ 1:1 từ Claude Project Desk", true)?;
        }
        let token = self.active_github_token()?;
        let identity = self.commit_identity(&ctx.root)?;
        let configs: Vec<(&str, &str)> = identity.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let git = |args: &[&str]| run_git(&ctx.root, &self.app_data_dir, args, Some(&token), &configs);
        // Nhánh chưa có trên GitHub thì fetch lỗi: push thẳng là đủ.
        if git(&["fetch", "origin", &branch])?.success {
            // -s ours: nội dung giữ nguyên bản trên máy, bản GitHub chỉ thành commit cha.
            let merge = git(&["merge", "-s", "ours", "--no-edit", "--allow-unrelated-histories", "FETCH_HEAD"])?;
            if !merge.success {
                return Err(git_failure("Không đồng bộ được", &merge, Some(&token)));
            }
        }
        self.git_push(project_id)
    }

    pub fn git_push(&self, project_id: &str) -> AppResult<GitActionResult> {
        let ctx = self.require_repo(project_id)?;
        ensure_project_file_excluded(&ctx.root, PROJECT_FILE_NAME)?;
        let status = self.collect_status(&ctx.root)?;
        if !status.head_exists {
            return Err("Chưa có commit nào để push. Hãy tạo commit đầu tiên trước.".into());
        }
        if status.detached {
            return Err("Đang ở trạng thái detached HEAD. Hãy checkout một nhánh trước khi push.".into());
        }
        let Some(branch) = status.branch.clone() else {
            return Err("Không xác định được nhánh hiện tại để push.".into());
        };
        if !status.has_remote {
            return Err("Chưa có remote 'origin'. Hãy tạo repo GitHub hoặc liên kết repo trước khi push.".into());
        }
        let token = self.active_github_token().map_err(|_| NO_GITHUB_TOKEN.to_string())?;
        let args: Vec<String> = if status.upstream.is_some() {
            vec!["push".to_string()]
        } else {
            vec![
                "push".to_string(),
                "-u".to_string(),
                "origin".to_string(),
                branch.clone(),
            ]
        };
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let mut output = run_git(&ctx.root, &self.app_data_dir, &arg_refs, Some(&token), &[])?;
        let mut overwritten: Vec<String> = Vec::new();

        // GitHub có commit mà máy chưa có: tự pull --rebase rồi push lại đúng một lần.
        if !output.success && is_behind_rejection(&output.combined()) {
            if status.files.iter().any(|f| !f.untracked) {
                return Err("GitHub có commit mới. Hãy commit các thay đổi đang dang dở rồi push lại.".into());
            }
            let remote_branch = status
                .upstream
                .as_deref()
                .and_then(|u| u.strip_prefix("origin/"))
                .unwrap_or(&branch)
                .to_string();
            // Rebase trước; đụng nhau thì gộp, ưu tiên bản trên máy.
            if self.sync_with_remote(&ctx.root, &remote_branch, Some(&token)).is_err() {
                overwritten = self.merge_preferring_local(&ctx.root, &remote_branch, Some(&token))?;
            }
            output = run_git(&ctx.root, &self.app_data_dir, &arg_refs, Some(&token), &[])?;
        }
        if !output.success {
            if let Some(friendly) = friendly_network_error(&output.combined(), Some(&token)) {
                return Err(friendly);
            }
            return Err(git_failure("Push thất bại", &output, Some(&token)));
        }
        // Cập nhật thông tin upstream sau lần push đầu.
        let mut refreshed = self.action_result(&ctx.root, &output, Some(&token))?;
        if !overwritten.is_empty() {
            refreshed.output = format!(
                "{}: {}\n{}",
                PREFERRED_LOCAL_NOTE,
                overwritten.join(", "),
                refreshed.output
            );
        }
        Ok(refreshed)
    }

    pub fn git_file_diff(&self, project_id: &str, rel_path: &str) -> AppResult<GitDiff> {
        let ctx = self.require_repo(project_id)?;
        let rel = normalize_relative(rel_path)?;
        let work_path = resolve_read(&ctx.root, &rel).ok();
        let work_bytes = match &work_path {
            Some(path) if path.is_file() => std::fs::read(path).ok(),
            _ => None,
        };
        let head = run_git(&ctx.root, &self.app_data_dir, &["show", &format!("HEAD:{}", rel)], None, &[]);
        let head_bytes: Option<Vec<u8>> = match head {
            Ok(out) if out.success => Some(out.stdout.into_bytes()),
            _ => None,
        };
        let existed_in_head = head_bytes.is_some();
        let exists_in_worktree = work_bytes.is_some();
        let mut note = None;
        if !existed_in_head && !exists_in_worktree {
            note = Some("File không có trong HEAD và không có trong working tree.".into());
        }
        let binary_or_large = |bytes: &Option<Vec<u8>>| -> bool {
            match bytes {
                None => false,
                Some(bytes) => {
                    bytes.len() as u64 > MAX_DIFF_BYTES
                        || bytes.iter().take(8192).any(|b| *b == 0)
                        || std::str::from_utf8(bytes).is_err()
                }
            }
        };
        if binary_or_large(&head_bytes) || binary_or_large(&work_bytes) {
            return Ok(GitDiff {
                path: rel,
                original: String::new(),
                modified: String::new(),
                binary: true,
                existed_in_head,
                exists_in_worktree,
                note: Some("File nhị phân hoặc quá lớn (giới hạn 1 MB) nên không hiển thị diff văn bản.".into()),
            });
        }
        let original = head_bytes
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        let modified = work_bytes
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        Ok(GitDiff {
            path: rel,
            original,
            modified,
            binary: false,
            existed_in_head,
            exists_in_worktree,
            note,
        })
    }
}

/// Gợi ý `.gitignore` tối thiểu nếu dự án chưa có (không ghi đè).
fn ensure_gitignore_hint(root: &Path) -> AppResult<()> {
    let gitignore = root.join(".gitignore");
    if gitignore.exists() {
        return Ok(());
    }
    // Không tự tạo .gitignore để tránh thay đổi source ngoài ý muốn của người dùng.
    let _ = root;
    Ok(())
}

/// Di chuyển toàn bộ nội dung thư mục nguồn sang thư mục đích (đích đã tồn tại).
fn move_dir_contents(src: &Path, dst: &Path) -> AppResult<()> {
    for entry in std::fs::read_dir(src)
        .map_err(|e| format!("Không đọc được thư mục tạm {}: {}", src.display(), e))?
    {
        let entry = entry.map_err(|e| format!("Không đọc được mục trong thư mục tạm: {}", e))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if to.exists() {
            return Err(format!(
                "Đích '{}' đã tồn tại khi chuyển dữ liệu clone.",
                to.display()
            ));
        }
        match std::fs::rename(&from, &to) {
            Ok(()) => {}
            Err(_) => {
                copy_recursive(&from, &to)?;
                if from.is_dir() {
                    let _ = std::fs::remove_dir_all(&from);
                } else {
                    let _ = std::fs::remove_file(&from);
                }
            }
        }
    }
    Ok(())
}

fn copy_recursive(src: &Path, dst: &Path) -> AppResult<()> {
    let meta = std::fs::symlink_metadata(src)
        .map_err(|e| format!("Không đọc được {}: {}", src.display(), e))?;
    if meta.file_type().is_symlink() {
        return Err("Không hỗ trợ sao chép symlink khi clone.".into());
    }
    if meta.is_dir() {
        ensure_dir(dst)?;
        for entry in std::fs::read_dir(src)
            .map_err(|e| format!("Không đọc được {}: {}", src.display(), e))?
        {
            let entry = entry.map_err(|e| format!("Không đọc được mục trong {}: {}", src.display(), e))?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = dst.parent() {
            ensure_dir(parent)?;
        }
        std::fs::copy(src, dst)
            .map_err(|e| format!("Không sao chép được {}: {}", src.display(), e))?;
    }
    Ok(())
}

// Keep imports used only in tests / docs happy.
#[allow(dead_code)]
fn _root_from_file(path: &Path) -> AppResult<PathBuf> {
    project_root_from_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::PROJECT_FILE_NAME;
    use crate::util::path_string;

    fn has_git() -> bool {
        Command::new("git").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
    }

    fn fixture() -> (tempfile::TempDir, AppState, String, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load(&dir.path().join("appdata")).unwrap();
        let parent = dir.path().join("projects");
        std::fs::create_dir_all(&parent).unwrap();
        let view = state
            .create_project("Git Demo", &path_string(&parent), None)
            .unwrap();
        let root = project_root_from_file(Path::new(&view.file_path)).unwrap();
        (dir, state, view.id, root)
    }

    #[test]
    fn branch_name_validation() {
        for good in ["main", "feature/login", "fix-123", "release/v1.2.3"] {
            assert!(validate_branch_name(good).is_ok(), "phải chấp nhận {good}");
        }
        for bad in ["", "  ", "-x", "a b", "a..b", "a//b", "a/", "/a", "a/.hidden", "a.lock", "a~1", "a^b", "a:b", "a?b", "a*b", "@", "a@{b}"] {
            assert!(validate_branch_name(bad).is_err(), "phải từ chối {bad:?}");
        }
    }

    #[test]
    fn remote_url_must_be_clean_https() {
        assert_eq!(
            normalize_remote_url(" https://github.com/octo/demo.git ").unwrap(),
            "https://github.com/octo/demo.git"
        );
        for bad in [
            "http://github.com/octo/demo.git",
            "git@github.com:octo/demo.git",
            "ssh://git@github.com/octo/demo.git",
            "https://user:pass@github.com/octo/demo.git",
            "https://ghp_secret@github.com/octo/demo.git",
            "https://github.com/octo/demo.git?token=abc",
            "https://github.com/octo/demo.git#frag",
            "file:///C:/repo",
            "https://github.com/octo/demo.git extra",
        ] {
            assert!(normalize_remote_url(bad).is_err(), "phải từ chối {bad:?}");
        }
        assert_eq!(
            remote_web_url("https://github.com/octo/demo.git").as_deref(),
            Some("https://github.com/octo/demo")
        );
        assert_eq!(
            remote_web_url("git@github.com:octo/demo.git").as_deref(),
            Some("https://github.com/octo/demo")
        );
        assert_eq!(remote_web_url("https://gitlab.com/octo/demo.git"), None);
    }

    #[test]
    fn parse_status_header_and_entries() {
        let raw = "## main...origin/main [ahead 2, behind 1]\0 M src/a.ts\0M  b.ts\0A  new.txt\0?? notes.md\0R  moved.txt\0old.txt\0UU conflict.ts\0";
        let status = parse_git_status(raw);
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.upstream.as_deref(), Some("origin/main"));
        assert_eq!(status.ahead, 2);
        assert_eq!(status.behind, 1);
        assert!(!status.detached);
        assert_eq!(status.files.len(), 6);
        let a = &status.files[0];
        assert_eq!(a.path, "src/a.ts");
        assert!(!a.staged && a.unstaged && !a.untracked);
        let b = &status.files[1];
        assert_eq!(b.path, "b.ts");
        assert!(b.staged && !b.unstaged);
        let n = &status.files[2];
        assert_eq!(n.path, "new.txt");
        assert!(n.staged);
        let u = &status.files[3];
        assert_eq!(u.path, "notes.md");
        assert!(u.untracked && !u.staged && !u.unstaged);
        let r = &status.files[4];
        assert_eq!(r.path, "moved.txt");
        assert_eq!(r.orig_path.as_deref(), Some("old.txt"));
        assert!(r.staged);
        let c = &status.files[5];
        assert!(c.conflicted);
        assert_eq!(status.conflicts, 1);
    }

    #[test]
    fn parse_status_special_headers() {
        let unborn = parse_git_status("## No commits yet on main\0?? a.txt\0");
        assert_eq!(unborn.branch.as_deref(), Some("main"));
        assert!(unborn.upstream.is_none());
        let detached = parse_git_status("## HEAD (no branch)\0");
        assert!(detached.detached);
        assert!(detached.branch.is_none());
        let plain = parse_git_status("## feature/x\0");
        assert_eq!(plain.branch.as_deref(), Some("feature/x"));
        assert!(plain.upstream.is_none());
        let gone = parse_git_status("## main...origin/main [gone]\0");
        assert_eq!(gone.branch.as_deref(), Some("main"));
        assert!(gone.upstream.is_none()); // upstream đã mất -> push phải dùng -u để thiết lập lại
        let no_commits_tracking = parse_git_status("## main...origin/main\0");
        assert_eq!(no_commits_tracking.upstream.as_deref(), Some("origin/main"));
    }

    #[test]
    fn gitignore_file_not_used_for_project_file_exclusion() {
        // File project phải được loại trừ bằng .git/info/exclude, không đụng .gitignore của người dùng.
        let (_dir, state, id, root) = fixture();
        if !has_git() {
            return;
        }
        std::fs::write(root.join(".gitignore"), "dist/\n").unwrap();
        state.git_init(&id).unwrap();
        let gitignore = std::fs::read_to_string(root.join(".gitignore")).unwrap();
        assert_eq!(gitignore, "dist/\n");
        let exclude = std::fs::read_to_string(root.join(".git").join("info").join("exclude")).unwrap_or_default();
        // File project phải được thêm vào .git/info/exclude (danh sách cục bộ, không commit).
        assert!(
            exclude
                .lines()
                .any(|line| matches!(line.trim(), ".claude-project.json" | "/.claude-project.json")),
            "info/exclude thiếu file project: {exclude}"
        );
        let status = state.git_status(&id).unwrap();
        assert!(status.is_repo);
        assert!(status.files.iter().all(|f| f.path != PROJECT_FILE_NAME), "{:?}", status.files);
        // .gitignore của người dùng là file thật, không bị ứng dụng sửa hay xóa.
        assert_eq!(
            std::fs::read_to_string(root.join(".gitignore")).unwrap(),
            "dist/\n"
        );
    }

    #[test]
    fn init_commit_branch_and_diff_flow() {
        if !has_git() {
            return;
        }
        let (_dir, state, id, root) = fixture();
        let initial = state.git_status(&id).unwrap();
        assert!(!initial.is_repo);

        let init = state.git_init(&id).unwrap();
        assert!(init.status.is_repo);
        assert_eq!(init.status.branch.as_deref(), Some("main"));
        assert!(!init.status.has_remote);
        assert!(!init.status.head_exists);

        std::fs::write(root.join("hello.txt"), "hello\n").unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("main.ts"), "console.log('hi');\n").unwrap();

        let status = state.git_status(&id).unwrap();
        let paths: Vec<&str> = status.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"hello.txt"));
        assert!(paths.contains(&"src/main.ts"));
        assert!(!paths.contains(&PROJECT_FILE_NAME));

        // Commit khi chưa cấu hình user.name/email: dùng danh tính dự phòng.
        let commit = state.git_commit(&id, "Initial commit", true).unwrap();
        assert!(!commit.commit.is_empty());
        assert!(commit.status.files.is_empty(), "{:?}", commit.status.files);
        assert!(commit.status.head_exists);
        // File project vẫn không được commit.
        let ls = run_git(&root, &state.app_data_dir, &["ls-files"], None, &[]).unwrap();
        assert!(ls.success);
        assert!(!ls.stdout.contains(PROJECT_FILE_NAME));
        assert!(ls.stdout.contains("hello.txt"));
        assert!(ls.stdout.contains("src/main.ts"));

        // Không có thay đổi -> commit báo lỗi rõ ràng.
        let err = state.git_commit(&id, "Empty", true).unwrap_err();
        assert!(err.contains("Không có thay đổi"));

        // Tạo nhánh, sửa file, commit tiếp.
        let created = state.git_create_branch(&id, "feature/demo").unwrap();
        assert_eq!(created.status.branch.as_deref(), Some("feature/demo"));
        std::fs::write(root.join("hello.txt"), "hello\nworld\n").unwrap();
        // Diff HEAD vs working tree.
        let diff = state.git_file_diff(&id, "hello.txt").unwrap();
        assert!(!diff.binary);
        assert_eq!(diff.original, "hello\n");
        assert_eq!(diff.modified, "hello\nworld\n");
        assert!(diff.existed_in_head && diff.exists_in_worktree);
        // File đã theo dõi nhưng chưa đổi: original == modified.
        let diff_tracked = state.git_file_diff(&id, "src/main.ts").unwrap();
        assert_eq!(diff_tracked.original, "console.log('hi');\n");
        assert_eq!(diff_tracked.modified, "console.log('hi');\n");
        assert!(diff_tracked.existed_in_head && diff_tracked.exists_in_worktree);
        // File mới chưa được Git theo dõi: coi như thêm mới (original rỗng).
        std::fs::write(root.join("new-file.txt"), "new\n").unwrap();
        let diff_untracked = state.git_file_diff(&id, "new-file.txt").unwrap();
        assert_eq!(diff_untracked.original, "");
        assert_eq!(diff_untracked.modified, "new\n");
        assert!(!diff_untracked.existed_in_head && diff_untracked.exists_in_worktree);
        let diff_missing = state.git_file_diff(&id, "nope.txt").unwrap();
        assert!(diff_missing.note.is_some());

        state.git_commit(&id, "Update hello", true).unwrap();
        let branches = state.git_branches(&id).unwrap();
        assert_eq!(branches.len(), 2);
        let current: Vec<&str> = branches.iter().filter(|b| b.current).map(|b| b.name.as_str()).collect();
        assert_eq!(current, vec!["feature/demo"]);
        let switched = state.git_checkout_branch(&id, "main").unwrap();
        assert_eq!(switched.status.branch.as_deref(), Some("main"));
        // Windows có thể có core.autocrlf=true nên chuẩn hóa CRLF trước khi so sánh.
        let restored = std::fs::read_to_string(root.join("hello.txt"))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(restored, "hello\n");

        // Push/pull khi chưa có remote/token -> thông báo đúng.
        let err = state.git_push(&id).unwrap_err();
        assert!(err.contains("remote 'origin'"));
        let err = state.git_pull(&id).unwrap_err();
        assert!(err.contains("upstream"));
    }

    #[test]
    fn push_without_github_token_reports_required_message() {
        if !has_git() {
            return;
        }
        let (_dir, state, id, root) = fixture();
        state.git_init(&id).unwrap();
        std::fs::write(root.join("a.txt"), "a").unwrap();
        state.git_commit(&id, "init", true).unwrap();
        state
            .git_bind_remote(&id, "https://github.com/example/demo.git")
            .unwrap();
        let status = state.git_status(&id).unwrap();
        assert!(status.has_remote);
        assert_eq!(status.remote_web_url.as_deref(), Some("https://github.com/example/demo"));
        let err = state.git_push(&id).unwrap_err();
        // Chưa có tài khoản GitHub trong state -> đúng thông báo yêu cầu.
        assert!(err.starts_with(NO_GITHUB_TOKEN), "{err}");
    }

    #[test]
    fn clone_rejects_non_empty_project_and_bad_url() {
        let (_dir, state, id, root) = fixture();
        std::fs::write(root.join("a.txt"), "a").unwrap();
        assert!(state.git_clone(&id, "https://github.com/example/demo.git").unwrap_err().contains("Chỉ clone được"));
        let (_dir2, state2, id2, _root2) = fixture();
        assert!(state2.git_clone(&id2, "http://example.com/x.git").is_err());
        assert!(state2.git_clone(&id2, "https://user:pass@github.com/x/y.git").is_err());
    }

    #[test]
    fn move_dir_contents_moves_clone_output() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(src.path().join(".git").join("objects")).unwrap();
        std::fs::write(src.path().join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(src.path().join("README.md"), "hi").unwrap();
        move_dir_contents(src.path(), dst.path()).unwrap();
        assert!(dst.path().join(".git").join("HEAD").is_file());
        assert_eq!(std::fs::read_to_string(dst.path().join("README.md")).unwrap(), "hi");
        assert_eq!(std::fs::read_dir(src.path()).unwrap().count(), 0);
    }

    #[test]
    fn detects_behind_rejection_only() {
        assert!(is_behind_rejection(" ! [rejected] main -> main (fetch first)"));
        assert!(is_behind_rejection(" ! [rejected] main -> main (non-fast-forward)"));
        assert!(!is_behind_rejection(" ! [remote rejected] main -> main (protected branch hook declined)"));
    }

    /// Tạo remote bare cục bộ + một bản clone khác đẩy trước một commit.
    fn diverged(other_file: &str) -> Option<(tempfile::TempDir, tempfile::TempDir, AppState, PathBuf)> {
        if !has_git() {
            return None;
        }
        let (dir, state, id, root) = fixture();
        let remote = tempfile::tempdir().unwrap();
        let url = remote.path().to_str().unwrap().to_string();
        let other = remote.path().join("other");
        let git = |cwd: &Path, args: &[&str]| {
            let id_cfg = [("user.name", "t"), ("user.email", "t@example.com")];
            let out = run_git(cwd, &state.app_data_dir, args, None, &id_cfg).unwrap();
            assert!(out.success, "{}", out.combined());
        };
        git(remote.path(), &["init", "--bare", "-b", "main", "bare.git"]);
        let bare = format!("{}/bare.git", url);
        state.git_init(&id).unwrap();
        std::fs::write(root.join("a.txt"), "a\n").unwrap();
        state.git_commit(&id, "init", true).unwrap();
        git(&root, &["remote", "add", "origin", &bare]);
        git(&root, &["push", "-u", "origin", "main"]);
        git(remote.path(), &["clone", &bare, "other"]);
        std::fs::write(other.join(other_file), "remote\n").unwrap();
        git(&other, &["add", "-A"]);
        git(&other, &["commit", "-m", "remote"]);
        git(&other, &["push"]);
        std::fs::write(root.join("a.txt"), "local\n").unwrap();
        state.git_commit(&id, "local", true).unwrap();
        Some((dir, remote, state, root))
    }

    #[test]
    fn sync_rebases_local_commit_onto_remote() {
        let Some((_dir, _remote, state, root)) = diverged("b.txt") else { return };
        state.sync_with_remote(&root, "main", None).unwrap();
        assert!(root.join("b.txt").is_file());
        let push = run_git(&root, &state.app_data_dir, &["push"], None, &[]).unwrap();
        assert!(push.success, "{}", push.combined());
    }

    #[test]
    fn pull_without_upstream_syncs_and_links_branch() {
        let Some((_dir, _remote, state, root)) = diverged("b.txt") else { return };
        let unset = run_git(&root, &state.app_data_dir, &["branch", "--unset-upstream"], None, &[]).unwrap();
        assert!(unset.success);
        let result = state.pull_without_upstream(&root).unwrap();
        assert_eq!(result.status.upstream.as_deref(), Some("origin/main"));
        assert!(root.join("b.txt").is_file());
    }

    #[test]
    fn merge_preferring_local_keeps_local_and_can_push() {
        let Some((_dir, _remote, state, root)) = diverged("a.txt") else { return };
        let files = state.merge_preferring_local(&root, "main", None).unwrap();
        assert_eq!(files, vec!["a.txt".to_string()]);
        let local = std::fs::read_to_string(root.join("a.txt")).unwrap();
        assert_eq!(local.trim(), "local");
        let push = run_git(&root, &state.app_data_dir, &["push"], None, &[]).unwrap();
        assert!(push.success, "{}", push.combined());
    }

    #[test]
    fn sync_conflict_aborts_and_keeps_local_source() {
        let Some((_dir, _remote, state, root)) = diverged("a.txt") else { return };
        let err = state.sync_with_remote(&root, "main", None).err().unwrap();
        assert!(err.contains("a.txt"), "{err}");
        assert!(!root.join(".git").join("rebase-merge").exists());
        let local = std::fs::read_to_string(root.join("a.txt")).unwrap();
        assert_eq!(local.trim(), "local");
    }

    #[test]
    fn redaction_removes_token_from_output() {
        let out = GitOutput {
            success: false,
            stdout: String::new(),
            stderr: "fatal: unable to access 'https://x-access-token:ghp_SECRET@github.com/a/b.git'".into(),
        };
        let msg = git_failure("Push thất bại", &out, Some("ghp_SECRET"));
        assert!(!msg.contains("ghp_SECRET"));
        assert!(msg.contains("***"));
    }
}
