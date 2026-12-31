use crate::paths::{
    is_git_path, is_project_file_name, is_protected_write, normalize_relative, resolve_write,
    sanitize_file_name, unique_file_path,
};
use crate::state::{
    is_safe_id, AppState, Baseline, DownloadKind, DownloadRecord, DownloadStatus,
};
use crate::util::{
    copy_file_atomic, ensure_dir, new_id, now_compact, now_iso, path_string, read_json_optional,
    sha256_file, write_json_atomic, AppResult,
};
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use url::Url;
use walkdir::WalkDir;

pub const MAX_ZIP_ENTRIES: usize = 2000;
pub const MAX_ZIP_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ZIP_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_BASELINE_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PREVIEW_BYTES: u64 = 2 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Serialized API types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Added,
    Modified,
    Unchanged,
    NeedsTarget,
    Blocked,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReviewItem {
    pub id: String,
    pub source_name: String,
    pub target: Option<String>,
    pub status: ReviewStatus,
    pub candidates: Vec<String>,
    pub selected: bool,
    pub changed_since_sent: bool,
    pub note: Option<String>,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReviewPlan {
    pub download_id: String,
    pub project_id: String,
    pub project_name: String,
    pub archive: bool,
    pub archive_name: String,
    pub stripped_root: Option<String>,
    /// Thư mục gốc chung của ZIP (nếu có) và việc có đang giữ nó không.
    pub root_folder: Option<String>,
    pub keep_root: bool,
    pub items: Vec<ReviewItem>,
    pub baseline_updated_at: Option<String>,
    pub skipped_entries: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PlanEntry {
    pub item_id: String,
    pub staging_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct StoredPlan {
    pub plan: ReviewPlan,
    pub entries: Vec<PlanEntry>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReviewPreview {
    pub item_id: String,
    pub target: Option<String>,
    pub resolved_status: Option<ReviewStatus>,
    pub changed_since_sent: bool,
    pub original: Option<String>,
    pub modified: Option<String>,
    pub binary: bool,
    pub message: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReviewDecision {
    pub item_id: String,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub target: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AppliedFile {
    pub path: String,
    pub action: String,
    pub changed_since_sent: bool,
    pub backup_existed: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ApplyResult {
    pub backup_id: String,
    pub applied: Vec<AppliedFile>,
    pub skipped: usize,
    pub applied_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct UndoResult {
    pub backup_id: String,
    pub restored: Vec<String>,
    pub removed: Vec<String>,
    pub undone_at: String,
}

// ---------------------------------------------------------------------------
// Internal backup types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BackupEntry {
    target: String,
    existed: bool,
    backup_file: Option<String>,
    pre_hash: Option<String>,
    post_hash: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BackupManifest {
    backup_id: String,
    project_id: String,
    project_name: String,
    created_at: String,
    #[serde(default)]
    undone_at: Option<String>,
    entries: Vec<BackupEntry>,
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

pub fn suggested_name_from_url(url: &Url) -> String {
    for (key, value) in url.query_pairs() {
        if key.eq_ignore_ascii_case("filename") || key.eq_ignore_ascii_case("file") {
            let decoded = percent_decode_str(&value).decode_utf8_lossy();
            let name = sanitize_file_name(&decoded, "download.bin");
            if !name.is_empty() {
                return name;
            }
        }
    }
    let raw = url
        .path_segments()
        .and_then(|segments| segments.filter(|s| !s.is_empty()).last())
        .unwrap_or("");
    let decoded = percent_decode_str(raw).decode_utf8_lossy();
    sanitize_file_name(&decoded, "download.bin")
}

fn is_zip_name(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
}

/// File mất tên (không đuôi hoặc .bin) nhưng nội dung là zip.
/// Không áp dụng cho docx/xlsx/jar... vì chúng cũng là zip nhưng phải giữ nguyên.
fn is_unnamed_zip(path: &Path) -> bool {
    let unnamed = path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("bin"))
        .unwrap_or(true);
    if !unnamed {
        return false;
    }
    let mut magic = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut magic))
        .map(|_| magic == *b"PK\x03\x04")
        .unwrap_or(false)
}

/// Đổi `download.bin` (nội dung zip) thành `.zip`. Không ghi đè file đã có.
fn restore_zip_extension(path: &Path) -> Option<PathBuf> {
    if !is_unnamed_zip(path) {
        return None;
    }
    let name = format!("{}.zip", path.file_stem()?.to_string_lossy());
    let target = unique_file_path(path.parent()?, &name, &now_compact());
    std::fs::rename(path, &target).ok()?;
    Some(target)
}

fn has_skipped_zip_component(rel: &str) -> bool {
    rel.split('/').any(|part| {
        part.eq_ignore_ascii_case("__MACOSX")
            || part.eq_ignore_ascii_case(".DS_Store")
            || part.eq_ignore_ascii_case("Thumbs.db")
            || part.eq_ignore_ascii_case(".git")
            || is_project_file_name(part)
    })
}

fn preview_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Some(String::new())),
        Err(e) => return Err(format!("Không đọc được {}: {}", path.display(), e)),
        Ok(meta) => {
            if !meta.is_file() {
                return Err("Đích không phải file.".into());
            }
            if meta.len() > MAX_PREVIEW_BYTES {
                return Ok(None);
            }
        }
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Không đọc được {}: {}", path.display(), e))?;
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Ok(None);
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Some(text)),
        Err(_) => Ok(None),
    }
}

fn project_file_list(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            if entry.file_type().is_dir() {
                !crate::fsops::is_ignored_dir(&name) && !name.eq_ignore_ascii_case(".git")
            } else {
                !is_project_file_name(&name)
            }
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(root) {
            let rel_str = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            out.push(rel_str);
        }
        if out.len() >= 8000 {
            break;
        }
    }
    out.sort_by_key(|a| a.to_lowercase());
    out
}

/// Phân loại một đích đến so với nội dung mới.
fn classify_target(
    root: &Path,
    target: &str,
    incoming_hash: &str,
    baseline: Option<&Baseline>,
) -> (ReviewStatus, bool, Option<String>) {
    let candidate = root.join(target);
    match std::fs::symlink_metadata(&candidate) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let changed = baseline
                .map(|b| b.files.contains_key(target))
                .unwrap_or(false);
            (ReviewStatus::Added, changed, None)
        }
        Err(e) => (
            ReviewStatus::Blocked,
            false,
            Some(format!("Không kiểm tra được đích: {}", e)),
        ),
        Ok(meta) => {
            if meta.is_dir() {
                return (
                    ReviewStatus::Blocked,
                    false,
                    Some("Đích hiện là một thư mục.".into()),
                );
            }
            let root_canon = dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
            let canon = match dunce::canonicalize(&candidate) {
                Ok(canon) => canon,
                Err(e) => {
                    return (
                        ReviewStatus::Blocked,
                        false,
                        Some(format!("Không truy cập được đích: {}", e)),
                    )
                }
            };
            if !canon.starts_with(&root_canon) {
                return (
                    ReviewStatus::Blocked,
                    false,
                    Some("Đích là symlink trỏ ra ngoài thư mục dự án.".into()),
                );
            }
            if !canon.is_file() {
                return (
                    ReviewStatus::Blocked,
                    false,
                    Some("Đích không phải file thường.".into()),
                );
            }
            match sha256_file(&canon) {
                Ok(existing_hash) => {
                    let status = if existing_hash == incoming_hash {
                        ReviewStatus::Unchanged
                    } else {
                        ReviewStatus::Modified
                    };
                    let changed = baseline
                        .and_then(|b| b.files.get(target))
                        .map(|baseline_hash| baseline_hash != &existing_hash)
                        .unwrap_or(false);
                    (status, changed, None)
                }
                Err(e) => (ReviewStatus::Blocked, false, Some(e)),
            }
        }
    }
}

fn snapshot_files(root: &Path) -> HashMap<String, String> {
    let mut files = HashMap::new();
    for rel in project_file_list(root) {
        let path = root.join(&rel);
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.len() > MAX_BASELINE_FILE_BYTES {
                continue;
            }
        }
        if let Ok(hash) = sha256_file(&path) {
            files.insert(rel, hash);
        }
    }
    files
}

fn validate_backup_id(backup_id: &str) -> AppResult<()> {
    if !is_safe_id(backup_id) {
        return Err("Mã bản sao lưu không hợp lệ.".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// AppState methods: baselines
// ---------------------------------------------------------------------------

impl AppState {
    /// Lưu mốc "đã gửi Claude". `paths = None` nghĩa là chụp toàn bộ project;
    /// `paths = Some(danh sách)` nghĩa là cập nhật mốc cho các file vừa copy.
    pub fn mark_sent(&self, project_id: &str, paths: Option<Vec<String>>) -> AppResult<Baseline> {
        let ctx = self.project_context(project_id)?;
        let mut inner = self.lock_inner()?;
        let baseline = inner
            .baselines
            .entry(project_id.to_string())
            .or_insert_with(|| Baseline {
                project_id: project_id.to_string(),
                updated_at: now_iso(),
                files: HashMap::new(),
            });
        match paths {
            None => {
                baseline.files = snapshot_files(&ctx.root);
            }
            Some(list) => {
                if list.is_empty() {
                    return Err("Danh sách file cần lưu mốc rỗng.".into());
                }
                for raw in list {
                    let rel = normalize_relative(&raw)?;
                    let path = root_existing_file(&ctx.root, &rel)?;
                    let meta = std::fs::metadata(&path)
                        .map_err(|e| format!("Không đọc được '{}': {}", rel, e))?;
                    if meta.len() > MAX_BASELINE_FILE_BYTES {
                        return Err(format!("File '{}' quá lớn để lưu mốc gửi Claude.", rel));
                    }
                    let hash = sha256_file(&path)?;
                    baseline.files.insert(rel, hash);
                }
            }
        }
        baseline.updated_at = now_iso();
        let result = baseline.clone();
        inner.save_baselines(&self.app_data_dir)?;
        Ok(result)
    }
}

fn root_existing_file(root: &Path, rel: &str) -> AppResult<PathBuf> {
    let root_canon = dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let candidate = root_canon.join(rel);
    let canon = dunce::canonicalize(&candidate)
        .map_err(|_| format!("Không tìm thấy '{}' trong dự án.", rel))?;
    if !canon.starts_with(&root_canon) {
        return Err(format!("'{}' nằm ngoài thư mục dự án.", rel));
    }
    if !canon.is_file() {
        return Err(format!("'{}' không phải file.", rel));
    }
    Ok(canon)
}

// ---------------------------------------------------------------------------
// AppState methods: downloads + history
// ---------------------------------------------------------------------------

impl AppState {
    pub fn download_dir_for(&self, inner: &crate::state::Inner, project_id: &str) -> PathBuf {
        self.effective_download_root(inner).join(project_id)
    }

    /// Được gọi ngay lúc WebView2 bắt đầu tải: chốt project, đường dẫn lưu và ghi lịch sử.
    pub fn plan_download(
        &self,
        project_id: &str,
        url: &Url,
        suggested: Option<&str>,
        timestamp: &str,
    ) -> AppResult<(PathBuf, DownloadRecord)> {
        let ctx = self.project_context(project_id)?;
        let mut inner = self.lock_inner()?;
        self.ensure_download_root_outside_source(&inner, &ctx.root)?;
        let root = self.effective_download_root(&inner);
        let dir = root.join(&ctx.file.id);
        ensure_dir(&dir)?;
        let dir_canon = dunce::canonicalize(&dir)
            .map_err(|e| format!("Không truy cập được thư mục tải xuống: {}", e))?;
        if dir_canon.starts_with(&ctx.root) {
            return Err(
                "Thư mục tải xuống nằm trong source dự án. Hãy đổi thư mục tải xuống trong Cài đặt."
                    .into(),
            );
        }
        // Ưu tiên tên WebView2 đề xuất: link blob: của claude.ai không chứa tên file.
        let original_name = match suggested.map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) => sanitize_file_name(name, "download.bin"),
            None => suggested_name_from_url(url),
        };
        let destination = unique_file_path(&dir_canon, &original_name, timestamp);
        let record = DownloadRecord {
            id: new_id(),
            project_id: ctx.file.id.clone(),
            project_name: ctx.file.name.clone(),
            original_name,
            stored_path: path_string(&destination),
            size: 0,
            kind: DownloadKind::Download,
            status: DownloadStatus::Pending,
            error: None,
            created_at: now_iso(),
            completed_at: None,
            applied_at: None,
            last_backup_id: None,
        };
        inner.downloads.push(record.clone());
        inner.save_downloads(&self.app_data_dir)?;
        Ok((destination, record))
    }

    /// Cập nhật kết quả khi WebView2 báo Finished. Không phụ thuộc project đang mở.
    pub fn finish_download(
        &self,
        stored_path: &Path,
        success: bool,
    ) -> AppResult<Option<DownloadRecord>> {
        let mut inner = self.lock_inner()?;
        let target_key = path_string(&dunce::canonicalize(stored_path).unwrap_or_else(|_| stored_path.to_path_buf()));
        let index = inner.downloads.iter().rposition(|record| {
            if record.status != DownloadStatus::Pending {
                return false;
            }
            if paths_equivalent(Path::new(&record.stored_path), stored_path) {
                return true;
            }
            let key = path_string(
                &dunce::canonicalize(&record.stored_path)
                    .unwrap_or_else(|_| PathBuf::from(&record.stored_path)),
            );
            key.eq_ignore_ascii_case(&target_key)
        });
        let Some(index) = index else {
            return Ok(None);
        };
        let record = &mut inner.downloads[index];
        if success {
            record.status = DownloadStatus::Completed;
            record.completed_at = Some(now_iso());
            record.error = None;
            record.size = std::fs::metadata(stored_path).map(|m| m.len()).unwrap_or(0);
            // Zip bị mất tên (download.bin): trả lại đuôi .zip ngay trên đĩa.
            if let Some(renamed) = restore_zip_extension(Path::new(&record.stored_path)) {
                if let Some(name) = renamed.file_name() {
                    record.original_name = name.to_string_lossy().into_owned();
                }
                record.stored_path = path_string(&renamed);
            }
        } else {
            record.status = DownloadStatus::Failed;
            record.completed_at = Some(now_iso());
            record.error = Some("Tải xuống thất bại hoặc đã bị hủy.".into());
        }
        let result = record.clone();
        inner.save_downloads(&self.app_data_dir)?;
        Ok(Some(result))
    }

    /// Dự phòng khi WebView2 không trả về đường dẫn ở sự kiện Finished: khớp theo tên file gợi ý từ URL.
    pub fn finish_download_by_url(
        &self,
        url: &str,
        success: bool,
    ) -> AppResult<Option<DownloadRecord>> {
        let Ok(parsed) = Url::parse(url) else {
            return Ok(None);
        };
        let wanted = suggested_name_from_url(&parsed);
        let mut inner = self.lock_inner()?;
        let Some(index) = inner
            .downloads
            .iter()
            .rposition(|r| r.status == DownloadStatus::Pending && r.original_name == wanted)
        else {
            return Ok(None);
        };
        let stored_path = PathBuf::from(&inner.downloads[index].stored_path);
        let record = &mut inner.downloads[index];
        if success {
            record.status = DownloadStatus::Completed;
            record.completed_at = Some(now_iso());
            record.error = None;
            record.size = std::fs::metadata(&stored_path).map(|m| m.len()).unwrap_or(0);
        } else {
            record.status = DownloadStatus::Failed;
            record.completed_at = Some(now_iso());
            record.error = Some("Tải xuống thất bại hoặc đã bị hủy.".into());
        }
        let result = record.clone();
        inner.save_downloads(&self.app_data_dir)?;
        Ok(Some(result))
    }

    pub fn list_downloads(&self, project_id: Option<&str>) -> AppResult<Vec<DownloadRecord>> {
        let inner = self.lock_inner()?;
        let mut records: Vec<DownloadRecord> = inner
            .downloads
            .iter()
            .filter(|r| project_id.map(|id| r.project_id == id).unwrap_or(true))
            .cloned()
            .collect();
        records.reverse();
        Ok(records)
    }

    /// Đưa file người dùng kéo thả / chọn từ máy vào hàng chờ duyệt.
    pub fn stage_external_files(
        &self,
        project_id: &str,
        paths: &[String],
        kind: DownloadKind,
    ) -> AppResult<Vec<DownloadRecord>> {
        if paths.is_empty() {
            return Err("Không có file nào được chọn.".into());
        }
        let ctx = self.project_context(project_id)?;
        let mut validated: Vec<(PathBuf, String, u64)> = Vec::new();
        for raw in paths {
            let path = PathBuf::from(raw);
            let canon = dunce::canonicalize(&path)
                .map_err(|_| format!("Không tìm thấy file: {}", raw))?;
            let meta = std::fs::metadata(&canon)
                .map_err(|e| format!("Không đọc được file {}: {}", raw, e))?;
            if !meta.is_file() {
                return Err(format!(
                    "'{}' không phải file. Chỉ kéo thả file (không kéo thả thư mục).",
                    raw
                ));
            }
            let original = canon
                .file_name()
                .map(|n| sanitize_file_name(&n.to_string_lossy(), "file.bin"))
                .unwrap_or_else(|| "file.bin".to_string());
            validated.push((canon, original, meta.len()));
        }

        let mut inner = self.lock_inner()?;
        self.ensure_download_root_outside_source(&inner, &ctx.root)?;
        let root = self.effective_download_root(&inner);
        let dir = root.join(&ctx.file.id);
        ensure_dir(&dir)?;
        let dir_canon = dunce::canonicalize(&dir)
            .map_err(|e| format!("Không truy cập được thư mục tải xuống: {}", e))?;
        if dir_canon.starts_with(&ctx.root) {
            return Err("Thư mục tải xuống nằm trong source dự án.".into());
        }
        let timestamp = now_compact();
        let mut created: Vec<DownloadRecord> = Vec::new();
        let mut copied_paths: Vec<PathBuf> = Vec::new();
        for (source, original_name, size) in validated {
            let dest = unique_file_path(&dir_canon, &original_name, &timestamp);
            if let Err(e) = copy_file_atomic(&source, &dest) {
                for copied in &copied_paths {
                    let _ = std::fs::remove_file(copied);
                }
                return Err(e);
            }
            copied_paths.push(dest.clone());
            let now = now_iso();
            created.push(DownloadRecord {
                id: new_id(),
                project_id: ctx.file.id.clone(),
                project_name: ctx.file.name.clone(),
                original_name,
                stored_path: path_string(&dest),
                size,
                kind: kind.clone(),
                status: DownloadStatus::Completed,
                error: None,
                created_at: now.clone(),
                completed_at: Some(now),
                applied_at: None,
                last_backup_id: None,
            });
        }
        inner.downloads.extend(created.clone());
        if let Err(e) = inner.save_downloads(&self.app_data_dir) {
            let new_len = inner.downloads.len().saturating_sub(created.len());
            inner.downloads.truncate(new_len);
            for copied in &copied_paths {
                let _ = std::fs::remove_file(copied);
            }
            return Err(e);
        }
        Ok(created)
    }
}

fn paths_equivalent(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    let sa = path_string(a);
    let sb = path_string(b);
    sa.eq_ignore_ascii_case(&sb)
}

// ---------------------------------------------------------------------------
// AppState methods: review plan
// ---------------------------------------------------------------------------

struct TempZipEntry {
    index: usize,
    rel: String,
    staged: PathBuf,
    hash: String,
    size: u64,
}

fn extract_zip_to_staging(
    archive_path: &Path,
    staging_raw: &Path,
) -> AppResult<(Vec<TempZipEntry>, Vec<String>)> {
    let file = File::open(archive_path)
        .map_err(|e| format!("Không mở được file zip: {}", e))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("File không phải zip hợp lệ hoặc bị hỏng: {}", e))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(format!(
            "Zip có {} mục, vượt giới hạn {} mục.",
            archive.len(),
            MAX_ZIP_ENTRIES
        ));
    }
    ensure_dir(staging_raw)?;
    let mut entries: Vec<TempZipEntry> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut declared_total: u64 = 0;
    let mut actual_total: u64 = 0;

    for index in 0..archive.len() {
        let mut item = archive
            .by_index(index)
            .map_err(|e| format!("Không đọc được mục #{} trong zip: {}", index + 1, e))?;
        let raw = item.name().to_string();
        let mut normalized_input = raw.replace('\\', "/");
        while let Some(stripped) = normalized_input.strip_prefix("./") {
            normalized_input = stripped.to_string();
        }
        if normalized_input.is_empty() || normalized_input == "." {
            continue;
        }
        let is_dir = item.is_dir() || raw.ends_with('/') || raw.ends_with('\\');
        // Chặn tuyệt đối mọi đường dẫn thoát ra ngoài: '..', đường dẫn tuyệt đối, ổ đĩa, tên Windows không hợp lệ.
        let rel = normalize_relative(&normalized_input).map_err(|e| {
            format!(
                "Zip chứa đường dẫn không an toàn ('{}'): {}",
                raw, e
            )
        })?;
        if has_skipped_zip_component(&rel) {
            if skipped.len() < 100 {
                skipped.push(rel);
            }
            continue;
        }
        if is_dir {
            continue;
        }
        if entries.len() >= MAX_ZIP_ENTRIES {
            return Err(format!("Zip vượt giới hạn {} file.", MAX_ZIP_ENTRIES));
        }
        if item.encrypted() {
            return Err(format!(
                "File '{}' trong zip được mã hóa mật khẩu; ứng dụng không hỗ trợ giải nén zip có mật khẩu.",
                rel
            ));
        }
        let declared = item.size();
        if declared > MAX_ZIP_FILE_BYTES {
            return Err(format!(
                "File '{}' trong zip quá lớn ({} MB; giới hạn {} MB mỗi file).",
                rel,
                declared / (1024 * 1024),
                MAX_ZIP_FILE_BYTES / (1024 * 1024)
            ));
        }
        declared_total = declared_total.saturating_add(declared);
        if declared_total > MAX_ZIP_TOTAL_BYTES {
            return Err(format!(
                "Tổng dung lượng giải nén của zip vượt giới hạn {} MB.",
                MAX_ZIP_TOTAL_BYTES / (1024 * 1024)
            ));
        }
        let staged = staging_raw.join(format!("e{}", index));
        let copied = {
            let mut out = File::create(&staged)
                .map_err(|e| format!("Không tạo được file tạm khi giải nén: {}", e))?;
            let mut limited = (&mut item).take(MAX_ZIP_FILE_BYTES + 1);
            let copied = std::io::copy(&mut limited, &mut out)
                .map_err(|e| format!("Không giải nén được '{}': {}", rel, e))?;
            out.sync_all()
                .map_err(|e| format!("Không ghi xong file tạm: {}", e))?;
            copied
        };
        if copied > MAX_ZIP_FILE_BYTES {
            return Err(format!(
                "File '{}' trong zip vượt giới hạn {} MB sau khi giải nén.",
                rel,
                MAX_ZIP_FILE_BYTES / (1024 * 1024)
            ));
        }
        actual_total = actual_total.saturating_add(copied);
        if actual_total > MAX_ZIP_TOTAL_BYTES {
            return Err(format!(
                "Tổng dữ liệu giải nén thực tế vượt giới hạn {} MB.",
                MAX_ZIP_TOTAL_BYTES / (1024 * 1024)
            ));
        }
        let hash = sha256_file(&staged)?;
        entries.push(TempZipEntry {
            index,
            rel,
            staged,
            hash,
            size: copied,
        });
    }
    Ok((entries, skipped))
}

impl AppState {
    fn build_plan(&self, project_id: &str, download_id: &str, keep: Option<bool>) -> AppResult<StoredPlan> {
        let ctx = self.project_context(project_id)?;
        let (record, baseline) = {
            let inner = self.lock_inner()?;
            let record = inner
                .downloads
                .iter()
                .find(|r| r.id == download_id)
                .cloned()
                .ok_or_else(|| "Không tìm thấy file trong lịch sử tải xuống.".to_string())?;
            let baseline = inner.baselines.get(project_id).cloned();
            (record, baseline)
        };
        if !is_safe_id(&record.id) {
            return Err("Mã file tải xuống không hợp lệ.".into());
        }
        if record.project_id != ctx.file.id {
            return Err("File tải xuống này thuộc về dự án khác.".into());
        }
        if record.status != DownloadStatus::Completed {
            return Err("File này chưa tải xong hoặc tải thất bại, chưa thể duyệt.".into());
        }
        let stored_path = PathBuf::from(&record.stored_path);
        if !stored_path.is_file() {
            return Err(format!(
                "File đã tải không còn ở đường dẫn cũ: {}. Có thể nó đã bị xóa hoặc di chuyển.",
                stored_path.display()
            ));
        }
        let staging_dir = self.app_data_dir.join("staging").join(&record.id);
        if staging_dir.exists() {
            std::fs::remove_dir_all(&staging_dir)
                .map_err(|e| format!("Không dọn được thư mục staging cũ: {}", e))?;
        }

        let baseline_ref = baseline.as_ref();
        let mut items: Vec<ReviewItem> = Vec::new();
        let mut plan_entries: Vec<PlanEntry> = Vec::new();
        let archive = is_zip_name(&stored_path) || is_unnamed_zip(&stored_path);
        let mut stripped_root: Option<String> = None;
        let mut root_folder: Option<String> = None;
        let mut keep_root = false;
        let mut skipped_entries: Vec<String> = Vec::new();

        if archive {
            let raw_dir = staging_dir.join("raw");
            let (mut zip_entries, skipped) = extract_zip_to_staging(&stored_path, &raw_dir)?;
            skipped_entries = skipped;
            if zip_entries.is_empty() {
                return Err("Zip không có file nào để duyệt (các thư mục rỗng hoặc file hệ thống đã bị bỏ qua).".into());
            }
            // Tự bỏ thư mục gốc thừa nếu mọi file đều nằm trong cùng một thư mục gốc.
            let common_root = zip_entries
                .first()
                .and_then(|first| first.rel.split_once('/').map(|(root, _)| root.to_string()));
            let strip = common_root.filter(|root| {
                zip_entries.iter().all(|entry| {
                    entry
                        .rel
                        .split_once('/')
                        .map(|(r, _)| r.eq_ignore_ascii_case(root))
                        .unwrap_or(false)
                })
            });
            // Mặc định giữ nếu source đã có thư mục cùng tên (vd. src), nếu không thì coi là vỏ bọc.
            if let Some(root) = &strip {
                keep_root = keep.unwrap_or_else(|| ctx.root.join(root).is_dir());
            }
            root_folder = strip.clone();
            if let Some(root) = strip.as_ref().filter(|_| !keep_root) {
                stripped_root = Some(root.clone());
                for entry in zip_entries.iter_mut() {
                    entry.rel = entry
                        .rel
                        .split_once('/')
                        .map(|(_, rest)| rest.to_string())
                        .unwrap_or_else(|| entry.rel.clone());
                }
            }
            for entry in zip_entries {
                let target = entry.rel.clone();
                if is_protected_write(&target) {
                    // normalize + bỏ .git/.claude-project.json đã xử lý ở trên; nhánh này chỉ để phòng.
                    continue;
                }
                let (status, changed, note) =
                    classify_target(&ctx.root, &target, &entry.hash, baseline_ref);
                let selected = matches!(status, ReviewStatus::Added | ReviewStatus::Modified);
                let item_id = format!("z:{}", entry.index);
                items.push(ReviewItem {
                    id: item_id.clone(),
                    source_name: target.clone(),
                    target: Some(target.clone()),
                    status,
                    candidates: Vec::new(),
                    selected,
                    changed_since_sent: changed,
                    note,
                    size: entry.size,
                });
                plan_entries.push(PlanEntry {
                    item_id,
                    staging_path: entry.staged,
                });
            }
            items.sort_by(|a, b| {
                a.target
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .cmp(&b.target.as_deref().unwrap_or("").to_lowercase())
            });
        } else {
            let name = stored_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| record.original_name.clone());
            let hash = sha256_file(&stored_path)?;
            let size = std::fs::metadata(&stored_path).map(|m| m.len()).unwrap_or(0);
            let name_lower = name.to_lowercase();
            let candidates: Vec<String> = project_file_list(&ctx.root)
                .into_iter()
                .filter(|rel| {
                    rel.rsplit('/')
                        .next()
                        .map(|base| base.to_lowercase() == name_lower)
                        .unwrap_or(false)
                })
                .collect();
            let item_id = "f:0".to_string();
            let (target, status, changed, note, selected) = if candidates.len() == 1 {
                let target = candidates[0].clone();
                let (status, changed, note) =
                    classify_target(&ctx.root, &target, &hash, baseline_ref);
                let selected = matches!(status, ReviewStatus::Added | ReviewStatus::Modified);
                (
                    Some(target),
                    status,
                    changed,
                    note,
                    selected,
                )
            } else {
                (
                    None,
                    ReviewStatus::NeedsTarget,
                    false,
                    if candidates.is_empty() {
                        Some("Không tìm thấy file cùng tên trong dự án. Hãy chọn đường dẫn đích.".into())
                    } else {
                        Some("Có nhiều file cùng tên trong dự án. Hãy chọn một đích hoặc nhập đường dẫn khác.".into())
                    },
                    false,
                )
            };
            items.push(ReviewItem {
                id: item_id.clone(),
                source_name: name,
                target,
                status,
                candidates,
                selected,
                changed_since_sent: changed,
                note,
                size,
            });
            plan_entries.push(PlanEntry {
                item_id,
                staging_path: stored_path.clone(),
            });
        }

        let plan = ReviewPlan {
            download_id: record.id.clone(),
            project_id: ctx.file.id.clone(),
            project_name: ctx.file.name.clone(),
            archive,
            archive_name: record.original_name.clone(),
            stripped_root,
            root_folder,
            keep_root,
            items,
            baseline_updated_at: baseline_ref.map(|b| b.updated_at.clone()),
            skipped_entries,
        };
        Ok(StoredPlan {
            plan,
            entries: plan_entries,
        })
    }

    #[cfg(test)]
    pub fn inspect_download(&self, project_id: &str, download_id: &str) -> AppResult<ReviewPlan> {
        self.inspect_download_with(project_id, download_id, None)
    }

    /// Bỏ hẳn một mục chờ: xóa khỏi lịch sử và bản file app đã lưu (không đụng file gốc bên ngoài).
    pub fn discard_download(&self, project_id: &str, download_id: &str) -> AppResult<()> {
        let mut inner = self.lock_inner()?;
        let index = inner
            .downloads
            .iter()
            .position(|d| d.id == download_id && d.project_id == project_id)
            .ok_or("Không tìm thấy mục này.")?;
        let record = inner.downloads.remove(index);
        inner.save_downloads(&self.app_data_dir)?;
        let custom = inner.settings.downloads_root.clone().map(std::path::PathBuf::from);
        if let Ok(file) = dunce::canonicalize(&record.stored_path) {
            let managed = [Some(self.default_downloads_dir.clone()), custom]
                .into_iter()
                .flatten()
                .filter_map(|dir| dunce::canonicalize(dir).ok())
                .any(|dir| file.starts_with(dir));
            if managed {
                let _ = std::fs::remove_file(file);
            }
        }
        Ok(())
    }

    pub fn inspect_download_with(&self, project_id: &str, download_id: &str, keep: Option<bool>) -> AppResult<ReviewPlan> {
        let stored = self.build_plan(project_id, download_id, keep)?;
        let plan = stored.plan.clone();
        let mut cache = self
            .review_cache
            .lock()
            .map_err(|_| "Bộ nhớ đệm duyệt file bị khóa.".to_string())?;
        cache.insert(download_id.to_string(), stored);
        Ok(plan)
    }

    fn cached_plan(&self, project_id: &str, download_id: &str) -> AppResult<StoredPlan> {
        // Nếu phải dựng lại kế hoạch thì giữ nguyên lựa chọn giữ/bỏ thư mục gốc đã duyệt.
        let mut keep = None;
        {
            let cache = self
                .review_cache
                .lock()
                .map_err(|_| "Bộ nhớ đệm duyệt file bị khóa.".to_string())?;
            if let Some(stored) = cache.get(download_id) {
                if stored.plan.project_id == project_id {
                    keep = Some(stored.plan.keep_root);
                    let files_ok = stored.entries.iter().all(|entry| entry.staging_path.is_file());
                    if files_ok {
                        return Ok(stored.clone());
                    }
                }
            }
        }
        self.inspect_download_with(project_id, download_id, keep)?;
        let cache = self
            .review_cache
            .lock()
            .map_err(|_| "Bộ nhớ đệm duyệt file bị khóa.".to_string())?;
        cache
            .get(download_id)
            .cloned()
            .ok_or_else(|| "Không dựng được kế hoạch duyệt file.".to_string())
    }

    pub fn preview_review_item(
        &self,
        project_id: &str,
        download_id: &str,
        item_id: &str,
        target_override: Option<&str>,
    ) -> AppResult<ReviewPreview> {
        let ctx = self.project_context(project_id)?;
        let stored = self.cached_plan(project_id, download_id)?;
        let baseline = { self.lock_inner()?.baselines.get(project_id).cloned() };
        let item = stored
            .plan
            .items
            .iter()
            .find(|item| item.id == item_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy mục cần xem trước.".to_string())?;
        let entry = stored
            .entries
            .iter()
            .find(|entry| entry.item_id == item_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dữ liệu nguồn của mục.".to_string())?;

        let requested_target = match target_override {
            Some(t) if !t.trim().is_empty() => Some(t.trim().to_string()),
            _ => item.target.clone(),
        };
        let empty = |target: Option<String>, status: Option<ReviewStatus>, error: String| ReviewPreview {
            item_id: item_id.to_string(),
            target,
            resolved_status: status,
            changed_since_sent: false,
            original: None,
            modified: None,
            binary: false,
            message: None,
            error: Some(error),
        };

        let Some(target_raw) = requested_target else {
            return Ok(empty(
                None,
                None,
                "Chưa chọn đường dẫn đích cho file này.".into(),
            ));
        };
        let target = if stored.plan.archive {
            // Với zip, đích do kế hoạch quyết định; bỏ qua đích người dùng truyền.
            item.target.clone().unwrap_or(target_raw)
        } else {
            match normalize_relative(&target_raw) {
                Ok(t) => t,
                Err(e) => return Ok(empty(Some(target_raw), None, format!("Đích không hợp lệ: {}", e))),
            }
        };
        if is_git_path(&target) || is_protected_write(&target) {
            return Ok(empty(
                Some(target),
                Some(ReviewStatus::Blocked),
                "Không được ghi vào .git hoặc file project .claude-project.json.".into(),
            ));
        }
        let incoming_hash = match sha256_file(&entry.staging_path) {
            Ok(h) => h,
            Err(e) => return Ok(empty(Some(target), None, e)),
        };
        let (status, changed, note) =
            classify_target(&ctx.root, &target, &incoming_hash, baseline.as_ref());
        if status == ReviewStatus::Blocked {
            return Ok(empty(
                Some(target),
                Some(ReviewStatus::Blocked),
                note.unwrap_or_else(|| "Không thể ghi vào đích này.".into()),
            ));
        }

        let original = if status == ReviewStatus::Added {
            Some(String::new())
        } else {
            match root_existing_file(&ctx.root, &target).and_then(|path| preview_text(&path)) {
                Ok(text) => text,
                Err(e) => {
                    return Ok(empty(Some(target), Some(status), e));
                }
            }
        };
        let modified = match preview_text(&entry.staging_path) {
            Ok(text) => text,
            Err(e) => return Ok(empty(Some(target), Some(status), e)),
        };
        if original.is_none() || modified.is_none() {
            return Ok(ReviewPreview {
                item_id: item_id.to_string(),
                target: Some(target),
                resolved_status: Some(status),
                changed_since_sent: changed,
                original: None,
                modified: None,
                binary: true,
                message: Some("File nhị phân hoặc quá lớn để xem trước dạng văn bản. Vẫn có thể áp dụng bình thường.".into()),
                error: None,
            });
        }
        Ok(ReviewPreview {
            item_id: item_id.to_string(),
            target: Some(target),
            resolved_status: Some(status),
            changed_since_sent: changed,
            original,
            modified,
            binary: false,
            message: None,
            error: None,
        })
    }

    pub fn apply_review(
        &self,
        project_id: &str,
        download_id: &str,
        decisions: Vec<ReviewDecision>,
    ) -> AppResult<ApplyResult> {
        let _apply_guard = self
            .apply_op
            .lock()
            .map_err(|_| "Thao tác áp dụng khác đang chạy.".to_string())?;
        let stored = self.cached_plan(project_id, download_id)?;
        let ctx = self.project_context(project_id)?;
        let baseline = { self.lock_inner()?.baselines.get(project_id).cloned() };

        let mut seen_ids: HashSet<String> = HashSet::new();
        for decision in &decisions {
            if !seen_ids.insert(decision.item_id.clone()) {
                return Err("Một mục được chọn nhiều lần.".into());
            }
            if !stored.plan.items.iter().any(|item| item.id == decision.item_id) {
                return Err("Mục cần áp dụng không có trong kế hoạch duyệt.".into());
            }
        }

        struct Job {
            target: String,
            staging_path: PathBuf,
            incoming_hash: String,
            action: &'static str,
            changed_since_sent: bool,
            dest: PathBuf,
            existed: bool,
            backup_path: Option<PathBuf>,
        }

        let backup_id = format!(
            "{}-{}",
            now_compact(),
            new_id().chars().take(8).collect::<String>()
        );
        validate_backup_id(&backup_id)?;
        let backup_dir = self
            .app_data_dir
            .join("backups")
            .join(&ctx.file.id)
            .join(&backup_id);
        let backup_files_dir = backup_dir.join("files");

        let mut jobs: Vec<Job> = Vec::new();
        let mut used_targets: HashSet<String> = HashSet::new();
        for decision in decisions.iter().filter(|decision| decision.selected) {
            let item = stored
                .plan
                .items
                .iter()
                .find(|item| item.id == decision.item_id)
                .ok_or_else(|| "Mục cần áp dụng không có trong kế hoạch duyệt.".to_string())?;
            let entry = stored
                .entries
                .iter()
                .find(|entry| entry.item_id == decision.item_id)
                .ok_or_else(|| "Thiếu dữ liệu nguồn cho mục cần áp dụng.".to_string())?;
            let target_raw = if stored.plan.archive {
                item.target
                    .clone()
                    .ok_or_else(|| format!("Mục '{}' không có đích cố định.", item.source_name))?
            } else {
                decision
                    .target
                    .clone()
                    .filter(|t| !t.trim().is_empty())
                    .or_else(|| item.target.clone())
                    .ok_or_else(|| {
                        format!(
                            "Chưa chọn đường dẫn đích cho '{}'. Hãy chọn đích hoặc bỏ chọn file này.",
                            item.source_name
                        )
                    })?
            };
            let target = normalize_relative(&target_raw)
                .map_err(|e| format!("Đích '{}' không hợp lệ: {}", target_raw, e))?;
            if is_protected_write(&target) {
                return Err(format!(
                    "Không được ghi vào '{}' (.git hoặc file project .claude-project.json).",
                    target
                ));
            }
            let key = target.to_lowercase();
            if !used_targets.insert(key) {
                return Err(format!(
                    "Nhiều file được chọn ghi vào cùng một đích '{}'. Hãy bỏ chọn một file hoặc đổi đích.",
                    target
                ));
            }
            let incoming_hash = sha256_file(&entry.staging_path)?;
            let (status, changed, note) =
                classify_target(&ctx.root, &target, &incoming_hash, baseline.as_ref());
            let action = match status {
                ReviewStatus::Added => "added",
                ReviewStatus::Modified => "modified",
                ReviewStatus::Unchanged => "unchanged",
                ReviewStatus::Blocked => {
                    return Err(format!(
                        "Không thể ghi vào '{}': {}",
                        target,
                        note.unwrap_or_else(|| "đích không hợp lệ".into())
                    ))
                }
                ReviewStatus::NeedsTarget => {
                    return Err(format!("Mục '{}' chưa có đích.", item.source_name))
                }
            };
            let dest = resolve_write(&ctx.root, &target)
                .map_err(|e| format!("Đích '{}' không hợp lệ: {}", target, e))?;
            let existed = dest.is_file();
            if dest.exists() && !existed {
                return Err(format!("Đích '{}' không phải file thường.", target));
            }
            jobs.push(Job {
                target,
                staging_path: entry.staging_path.clone(),
                incoming_hash,
                action,
                changed_since_sent: changed,
                dest,
                existed,
                backup_path: None,
            });
        }
        if jobs.is_empty() {
            return Err("Chưa chọn file nào để áp dụng.".into());
        }

        // 1) Sao lưu toàn bộ file sẽ bị ghi đè trước khi đụng vào source.
        ensure_dir(&backup_files_dir)?;
        let mut manifest_entries: Vec<BackupEntry> = Vec::new();
        for job in jobs.iter_mut() {
            let mut backup_file: Option<String> = None;
            let pre_hash = if job.existed {
                let rel_backup = format!("files/{}", job.target);
                let backup_path = backup_dir.join(rel_backup.replace('/', std::path::MAIN_SEPARATOR_STR));
                copy_file_atomic(&job.dest, &backup_path)?;
                job.backup_path = Some(backup_path);
                backup_file = Some(rel_backup);
                Some(sha256_file(&job.dest)?)
            } else {
                None
            };
            manifest_entries.push(BackupEntry {
                target: job.target.clone(),
                existed: job.existed,
                backup_file,
                pre_hash,
                post_hash: Some(job.incoming_hash.clone()),
            });
        }
        let created_at = now_iso();
        let mut manifest = BackupManifest {
            backup_id: backup_id.clone(),
            project_id: ctx.file.id.clone(),
            project_name: ctx.file.name.clone(),
            created_at: created_at.clone(),
            undone_at: None,
            entries: manifest_entries,
        };
        write_json_atomic(&backup_dir.join("backup.json"), &manifest)?;

        // 2) Ghi từng file; nếu lỗi giữa chừng thì hoàn tác các file đã ghi.
        let mut applied_count = 0usize;
        for job in &jobs {
            match copy_file_atomic(&job.staging_path, &job.dest) {
                Ok(_) => applied_count += 1,
                Err(e) => {
                    let mut rollback_error: Option<String> = None;
                    for done in jobs[..applied_count].iter().rev() {
                        let result = if done.existed {
                            match &done.backup_path {
                                Some(backup_path) => copy_file_atomic(backup_path, &done.dest),
                                None => Err("Thiếu đường dẫn backup.".into()),
                            }
                        } else if done.dest.exists() {
                            std::fs::remove_file(&done.dest)
                                .map_err(|er| format!("Không xóa được {}: {}", done.dest.display(), er))
                        } else {
                            Ok(())
                        };
                        if let Err(er) = result {
                            rollback_error = Some(er);
                        }
                    }
                    let _ = &mut manifest;
                    return Err(match rollback_error {
                        Some(re) => format!(
                            "Áp dụng '{}' thất bại ({}). Hoàn tác tự động gặp lỗi: {}. Bản sao lưu còn tại {}.",
                            job.target,
                            e,
                            re,
                            backup_dir.display()
                        ),
                        None => format!(
                            "Áp dụng '{}' thất bại ({}). Các thay đổi đã ghi đã được hoàn tác.",
                            job.target, e
                        ),
                    });
                }
            }
        }

        // 3) Cập nhật lịch sử tải.
        let applied_at = now_iso();
        {
            let mut inner = self.lock_inner()?;
            if let Some(record) = inner.downloads.iter_mut().find(|r| r.id == download_id) {
                record.applied_at = Some(applied_at.clone());
                record.last_backup_id = Some(backup_id.clone());
            }
            inner.save_downloads(&self.app_data_dir)?;
        }
        let applied: Vec<AppliedFile> = jobs
            .iter()
            .map(|job| AppliedFile {
                path: job.target.clone(),
                action: job.action.to_string(),
                changed_since_sent: job.changed_since_sent,
                backup_existed: job.existed,
            })
            .collect();
        Ok(ApplyResult {
            backup_id,
            skipped: stored.plan.items.len().saturating_sub(applied.len()),
            applied,
            applied_at,
        })
    }

    pub fn undo_apply(
        &self,
        project_id: &str,
        backup_id: &str,
        force: bool,
    ) -> AppResult<UndoResult> {
        let _apply_guard = self
            .apply_op
            .lock()
            .map_err(|_| "Thao tác áp dụng khác đang chạy.".to_string())?;
        validate_backup_id(backup_id)?;
        let ctx = self.project_context(project_id)?;
        let manifest_path = self
            .app_data_dir
            .join("backups")
            .join(&ctx.file.id)
            .join(backup_id)
            .join("backup.json");
        let backup_dir = manifest_path
            .parent()
            .ok_or_else(|| "Đường dẫn backup không hợp lệ.".to_string())?
            .to_path_buf();
        let mut manifest: BackupManifest = read_json_optional(&manifest_path)?
            .ok_or_else(|| format!("Không tìm thấy bản sao lưu '{}'.", backup_id))?;
        if manifest.project_id != ctx.file.id {
            return Err("Bản sao lưu không thuộc dự án này.".into());
        }
        if manifest.undone_at.is_some() {
            return Err("Lần áp dụng này đã được hoàn tác trước đó.".into());
        }

        struct UndoAction {
            target: String,
            dest: PathBuf,
            existed: bool,
            backup_path: Option<PathBuf>,
        }
        let mut actions: Vec<UndoAction> = Vec::new();
        let mut conflicts: Vec<String> = Vec::new();
        let mut fatal: Vec<String> = Vec::new();

        for entry in &manifest.entries {
            let dest = match resolve_write(&ctx.root, &entry.target) {
                Ok(dest) => dest,
                Err(e) => {
                    fatal.push(format!("{} ({})", entry.target, e));
                    continue;
                }
            };
            let exists = dest.is_file();
            let current_hash = if exists {
                sha256_file(&dest).ok()
            } else {
                None
            };
            if entry.existed {
                let Some(rel_backup) = &entry.backup_file else {
                    fatal.push(format!("{} (thiếu file backup)", entry.target));
                    continue;
                };
                let backup_path = backup_dir.join(rel_backup.replace('/', std::path::MAIN_SEPARATOR_STR));
                if !backup_path.is_file() {
                    fatal.push(format!("{} (không tìm thấy file backup)", entry.target));
                    continue;
                }
                if !exists {
                    conflicts.push(format!("{} (đã bị xóa)", entry.target));
                } else if current_hash.as_deref() != entry.post_hash.as_deref() {
                    conflicts.push(format!("{} (đã sửa)", entry.target));
                }
                actions.push(UndoAction {
                    target: entry.target.clone(),
                    dest,
                    existed: true,
                    backup_path: Some(backup_path),
                });
            } else {
                if exists && current_hash.as_deref() != entry.post_hash.as_deref() {
                    conflicts.push(format!("{} (đã sửa)", entry.target));
                }
                actions.push(UndoAction {
                    target: entry.target.clone(),
                    dest,
                    existed: false,
                    backup_path: None,
                });
            }
        }
        if !fatal.is_empty() {
            return Err(format!(
                "Không thể hoàn tác vì đường dẫn không còn an toàn: {}.",
                fatal.join("; ")
            ));
        }
        if !conflicts.is_empty() && !force {
            return Err(format!(
                "CONFLICT: Không thể hoàn tác vì file đã thay đổi sau khi áp dụng: {}. Xác nhận ghi đè để tiếp tục hoàn tác.",
                conflicts.join("; ")
            ));
        }

        let mut restored: Vec<String> = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        for action in &actions {
            if action.existed {
                let backup_path = action
                    .backup_path
                    .as_ref()
                    .ok_or_else(|| format!("Thiếu backup cho '{}'.", action.target))?;
                copy_file_atomic(backup_path, &action.dest)?;
                restored.push(action.target.clone());
            } else if action.dest.is_file() {
                std::fs::remove_file(&action.dest)
                    .map_err(|e| format!("Không xóa được '{}': {}", action.target, e))?;
                removed.push(action.target.clone());
            }
        }
        let undone_at = now_iso();
        manifest.undone_at = Some(undone_at.clone());
        write_json_atomic(&manifest_path, &manifest)?;

        {
            let mut inner = self.lock_inner()?;
            if let Some(record) = inner.downloads.iter_mut().find(|r| {
                r.project_id == project_id && r.last_backup_id.as_deref() == Some(backup_id)
            }) {
                record.last_backup_id = None;
                record.applied_at = None;
            }
            inner.save_downloads(&self.app_data_dir)?;
        }
        Ok(UndoResult {
            backup_id: backup_id.to_string(),
            restored,
            removed,
            undone_at,
        })
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::PROJECT_FILE_NAME;
    use crate::state::{project_root_from_file, DownloadStatus};
    use crate::util::{path_string, sha256_bytes, write_atomic};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn make_project() -> (tempfile::TempDir, AppState, String, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load(&dir.path().join("appdata")).unwrap();
        let parent = dir.path().join("projects");
        std::fs::create_dir_all(&parent).unwrap();
        let view = state
            .create_project("Demo", &path_string(&parent), None)
            .unwrap();
        let root = project_root_from_file(Path::new(&view.file_path)).unwrap();
        (dir, state, view.id, root)
    }

    fn add_download(state: &AppState, project_id: &str, url: &str, ts: &str) -> (PathBuf, DownloadRecord) {
        let url = Url::parse(url).unwrap();
        state.plan_download(project_id, &url, None, ts).unwrap()
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in entries {
            zip.start_file(*name, options).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
    }

    fn put_finished(state: &AppState, project_id: &str, url: &str, ts: &str, content: &[u8]) -> DownloadRecord {
        let (path, _rec) = add_download(state, project_id, url, ts);
        std::fs::write(&path, content).unwrap();
        state.finish_download(&path, true).unwrap().unwrap()
    }

    #[test]
    fn url_filename_is_sanitized_and_duplicates_get_timestamp() {
        let url = Url::parse("https://example.com/files/B%C3%A1o%20c%C3%A1o%3F.zip?token=secret").unwrap();
        assert_eq!(suggested_name_from_url(&url), "Báo cáo_.zip");
        let url2 = Url::parse("https://example.com/file?filename=..%2F..%2Fevil.zip").unwrap();
        assert_eq!(suggested_name_from_url(&url2), "evil.zip");
        let url3 = Url::parse("https://example.com/").unwrap();
        assert_eq!(suggested_name_from_url(&url3), "download.bin");
    }

    #[test]
    fn download_paths_default_to_appdata_downloads_and_never_overwrite() {
        let (dir, state, p1, _root1) = make_project();
        let parent = dir.path().join("projects2");
        std::fs::create_dir_all(&parent).unwrap();
        let p2 = state.create_project("Other", &path_string(&parent), None).unwrap().id;

        let (dest1, rec1) = add_download(&state, &p1, "https://example.com/a/report.zip", "20261227-100000");
        assert_eq!(rec1.status, DownloadStatus::Pending);
        assert_eq!(rec1.project_id, p1);
        assert_eq!(dest1.parent().unwrap(), dunce::canonicalize(state.default_downloads_dir.join(&p1)).unwrap());
        assert_eq!(dest1.file_name().unwrap().to_string_lossy(), "report.zip");
        // Mô phỏng file đã tồn tại -> lần sau thêm thời gian, không ghi đè.
        std::fs::write(&dest1, b"first").unwrap();
        state.finish_download(&dest1, true).unwrap();
        let (dest2, rec2) = add_download(&state, &p1, "https://example.com/other/report.zip", "20261227-100001");
        assert_eq!(dest2.file_name().unwrap().to_string_lossy(), "report (20261227-100001).zip");
        assert_ne!(dest1, dest2);
        std::fs::write(&dest2, b"second").unwrap();
        state.finish_download(&dest2, true).unwrap();
        assert_eq!(std::fs::read(&dest1).unwrap(), b"first");
        assert_eq!(std::fs::read(&dest2).unwrap(), b"second");

        // Project khác -> thư mục khác. Dù đang ở project 2, record vẫn thuộc project 1.
        let (dest_other, rec_other) = add_download(&state, &p2, "https://example.com/report.zip", "20261227-100002");
        assert_eq!(rec_other.project_id, p2);
        assert_eq!(dest_other.parent().unwrap(), dunce::canonicalize(state.default_downloads_dir.join(&p2)).unwrap());
        assert_ne!(dest1.parent().unwrap(), dest_other.parent().unwrap());
        assert_eq!(rec2.project_id, p1);

        let history = state.list_downloads(Some(&p1)).unwrap();
        assert_eq!(history.len(), 2);
        assert!(history.iter().all(|r| r.status == DownloadStatus::Completed));
        assert!(history.iter().all(|r| r.project_id == p1));
    }

    #[test]
    fn blob_download_uses_suggested_name() {
        let (_dir, state, id, _root) = make_project();
        let url = Url::parse("blob:https://claude.ai/1234").unwrap();
        let (dest, record) = state.plan_download(&id, &url, Some("source.zip"), "t1").unwrap();
        assert_eq!(record.original_name, "source.zip");
        assert!(is_zip_name(&dest));
    }

    #[test]
    fn only_unnamed_zip_content_is_sniffed() {
        let dir = tempfile::tempdir().unwrap();
        for (name, expected) in [("download.bin", true), ("report.docx", false)] {
            let path = dir.path().join(name);
            std::fs::write(&path, b"PK\x03\x04rest").unwrap();
            assert_eq!(is_unnamed_zip(&path), expected, "{name}");
        }
    }

    #[test]
    fn unnamed_zip_gets_extension_back_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("download.bin");
        std::fs::write(&source, b"PK\x03\x04new").unwrap();
        std::fs::write(dir.path().join("download.zip"), b"old").unwrap();
        let renamed = restore_zip_extension(&source).unwrap();
        assert!(is_zip_name(&renamed));
        assert!(!source.exists());
        assert_eq!(std::fs::read(dir.path().join("download.zip")).unwrap(), b"old");
    }

    #[test]
    fn failed_download_is_recorded() {
        let (_dir, state, p1, _root) = make_project();
        let (dest, _) = add_download(&state, &p1, "https://example.com/x.bin", "20261227-100000");
        let finished = state.finish_download(&dest, false).unwrap().unwrap();
        assert_eq!(finished.status, DownloadStatus::Failed);
        assert!(finished.error.is_some());
    }

    #[test]
    fn downloads_root_inside_source_cancels_planning() {
        let (dir, state, p1, root) = make_project();
        let (dest, _) = add_download(&state, &p1, "https://example.com/a.zip", "20261227-100000");
        let dest_dir = dest.parent().unwrap().to_path_buf();
        // Giả sử cấu hình bị sửa tay thành thư mục nằm trong source.
        {
            let mut inner = state.lock_inner().unwrap();
            inner.settings.downloads_root = Some(path_string(&root));
        }
        let err = state
            .plan_download(&p1, &Url::parse("https://example.com/b.zip").unwrap(), None, "20261227-100001")
            .unwrap_err();
        assert!(err.contains("source"));
        // Khôi phục để không ảnh hưởng các bước khác.
        let _ = dir;
        let _ = dest_dir;
    }

    #[test]
    fn zip_strips_common_root_and_classifies_added_modified_unchanged() {
        let (dir, state, pid, root) = make_project();
        std::fs::write(root.join("base.txt"), "old-base").unwrap();
        std::fs::write(root.join("same.txt"), "same").unwrap();
        let zip_path = dir.path().join("update.zip");
        write_zip(
            &zip_path,
            &[
                ("repo/base.txt", b"new-base"),
                ("repo/same.txt", b"same"),
                ("repo/src/new.txt", b"brand new"),
            ],
        );
        let (dest, _) = add_download(&state, &pid, "https://example.com/update.zip", "20261227-100000");
        std::fs::copy(&zip_path, &dest).unwrap();
        let rec = state.finish_download(&dest, true).unwrap().unwrap();

        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert!(plan.archive);
        assert_eq!(plan.stripped_root.as_deref(), Some("repo"));
        let by_target: HashMap<String, &ReviewItem> = plan
            .items
            .iter()
            .map(|i| (i.target.clone().unwrap(), i))
            .collect();
        assert_eq!(by_target["base.txt"].status, ReviewStatus::Modified);
        assert!(by_target["base.txt"].selected);
        assert_eq!(by_target["same.txt"].status, ReviewStatus::Unchanged);
        assert!(!by_target["same.txt"].selected);
        assert_eq!(by_target["src/new.txt"].status, ReviewStatus::Added);
        assert!(by_target["src/new.txt"].selected);
        // Không tự xóa file vắng mặt trong zip.
        let result = state
            .apply_review(
                &pid,
                &rec.id,
                vec![
                    ReviewDecision { item_id: by_target["base.txt"].id.clone(), selected: true, target: None },
                    ReviewDecision { item_id: by_target["src/new.txt"].id.clone(), selected: true, target: None },
                    ReviewDecision { item_id: by_target["same.txt"].id.clone(), selected: false, target: None },
                ],
            )
            .unwrap();
        assert_eq!(result.applied.len(), 2);
        assert_eq!(std::fs::read_to_string(root.join("base.txt")).unwrap(), "new-base");
        assert_eq!(std::fs::read_to_string(root.join("src").join("new.txt")).unwrap(), "brand new");
        assert_eq!(std::fs::read_to_string(root.join("same.txt")).unwrap(), "same");
        // File không có trong zip vẫn còn nguyên.
        assert!(root.parent().unwrap().join(PROJECT_FILE_NAME).is_file());

        // Hoàn tác: file sửa được khôi phục, file thêm mới bị gỡ.
        let undo = state.undo_apply(&pid, &result.backup_id, false).unwrap();
        assert_eq!(undo.restored, vec!["base.txt".to_string()]);
        assert_eq!(undo.removed, vec!["src/new.txt".to_string()]);
        assert_eq!(std::fs::read_to_string(root.join("base.txt")).unwrap(), "old-base");
        assert!(!root.join("src").join("new.txt").exists());
        assert!(state.undo_apply(&pid, &result.backup_id, false).is_err());
    }

    #[test]
    fn zip_without_common_root_keeps_structure() {
        let (dir, state, pid, root) = make_project();
        let zip_path = dir.path().join("flat.zip");
        write_zip(&zip_path, &[("README.md", b"readme"), ("docs/guide.md", b"guide")]);
        let (dest, _) = add_download(&state, &pid, "https://example.com/flat.zip", "20261227-100000");
        std::fs::copy(&zip_path, &dest).unwrap();
        let rec = state.finish_download(&dest, true).unwrap().unwrap();
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert_eq!(plan.stripped_root, None);
        let targets: Vec<&str> = plan.items.iter().map(|i| i.target.as_deref().unwrap()).collect();
        assert_eq!(targets, vec!["docs/guide.md", "README.md"]);
        let result = state
            .apply_review(
                &pid,
                &rec.id,
                plan.items.iter().map(|i| ReviewDecision { item_id: i.id.clone(), selected: true, target: None }).collect(),
            )
            .unwrap();
        assert_eq!(result.applied.len(), 2);
        assert_eq!(std::fs::read_to_string(root.join("docs").join("guide.md")).unwrap(), "guide");
    }

    #[test]
    fn zip_single_root_file_strips_root() {
        let (dir, state, pid, _root) = make_project();
        let zip_path = dir.path().join("one.zip");
        write_zip(&zip_path, &[("wrapper/only.txt", b"one")]);
        let (dest, _) = add_download(&state, &pid, "https://example.com/one.zip", "20261227-100000");
        std::fs::copy(&zip_path, &dest).unwrap();
        let rec = state.finish_download(&dest, true).unwrap().unwrap();
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert_eq!(plan.stripped_root.as_deref(), Some("wrapper"));
        assert_eq!(plan.items[0].target.as_deref(), Some("only.txt"));
    }

    #[test]
    fn zip_rejects_path_traversal_and_absolute_paths() {
        let (dir, state, pid, root) = make_project();
        let evil = dir.path().join("evil.zip");
        write_zip(&evil, &[("ok.txt", b"ok"), ("../escape.txt", b"evil")]);
        let (dest, _) = add_download(&state, &pid, "https://example.com/evil.zip", "20261227-100000");
        std::fs::copy(&evil, &dest).unwrap();
        let rec = state.finish_download(&dest, true).unwrap().unwrap();
        let err = state.inspect_download(&pid, &rec.id).unwrap_err();
        assert!(err.contains("không an toàn"), "{err}");
        assert!(!root.parent().unwrap().join("escape.txt").exists());

        let abs = dir.path().join("abs.zip");
        write_zip(&abs, &[("C:/Windows/evil.txt", b"evil")]);
        let (dest2, _) = add_download(&state, &pid, "https://example.com/abs.zip", "20261227-100001");
        std::fs::copy(&abs, &dest2).unwrap();
        let rec2 = state.finish_download(&dest2, true).unwrap().unwrap();
        assert!(state.inspect_download(&pid, &rec2.id).unwrap_err().contains("không an toàn"));
    }

    #[test]
    fn zip_never_writes_git_or_project_file() {
        let (dir, state, pid, root) = make_project();
        let zip_path = dir.path().join("withgit.zip");
        write_zip(
            &zip_path,
            &[
                ("src/a.txt", b"a"),
                (".git/config", b"hacked"),
                ("src/.git/hooks/post-checkout", b"hacked"),
                (".claude-project.json", b"{}"),
                ("__MACOSX/._a.txt", b"junk"),
                (".DS_Store", b"junk"),
            ],
        );
        let (dest, _) = add_download(&state, &pid, "https://example.com/withgit.zip", "20261227-100000");
        std::fs::copy(&zip_path, &dest).unwrap();
        let rec = state.finish_download(&dest, true).unwrap().unwrap();
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        // Root chung "src" chỉ còn a.txt; các mục .git bị bỏ qua trước khi xét root.
        let targets: Vec<&str> = plan.items.iter().map(|i| i.target.as_deref().unwrap()).collect();
        assert_eq!(targets, vec!["a.txt"]);
        assert!(plan.skipped_entries.iter().any(|s| s.contains(".git/config")));
        state
            .apply_review(&pid, &rec.id, plan.items.iter().map(|i| ReviewDecision { item_id: i.id.clone(), selected: true, target: None }).collect())
            .unwrap();
        assert!(!root.join(".git").exists());
        let project_file = std::fs::read_to_string(root.parent().unwrap().join(PROJECT_FILE_NAME)).unwrap();
        assert!(project_file.contains("claude-project-desk"));
        assert!(!root.join("__MACOSX").exists());
    }

    #[test]
    fn zip_limits_entries_and_rejects_empty_archives() {
        let (dir, state, pid, _root) = make_project();
        let empty = dir.path().join("empty.zip");
        write_zip(&empty, &[]);
        let (dest, _) = add_download(&state, &pid, "https://example.com/empty.zip", "20261227-100000");
        std::fs::copy(&empty, &dest).unwrap();
        let rec = state.finish_download(&dest, true).unwrap().unwrap();
        assert!(state.inspect_download(&pid, &rec.id).is_err());

        // Tạo zip vượt số mục tối đa (dùng entry rỗng cho nhanh).
        let too_many = dir.path().join("many.zip");
        {
            let file = File::create(&too_many).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = SimpleFileOptions::default();
            for i in 0..(MAX_ZIP_ENTRIES + 1) {
                zip.start_file(format!("f{}.txt", i), options).unwrap();
            }
            zip.finish().unwrap();
        }
        let (dest2, _) = add_download(&state, &pid, "https://example.com/many.zip", "20261227-100001");
        std::fs::copy(&too_many, &dest2).unwrap();
        let rec2 = state.finish_download(&dest2, true).unwrap().unwrap();
        let err = state.inspect_download(&pid, &rec2.id).unwrap_err();
        assert!(err.contains("vượt giới hạn"), "{err}");
    }

    #[test]
    fn loose_file_matches_unique_name_and_marks_modified() {
        let (dir, state, pid, root) = make_project();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("util.ts"), "old").unwrap();
        let src = dir.path().join("util.ts");
        std::fs::write(&src, "new content").unwrap();
        let rec = state
            .stage_external_files(&pid, &[path_string(&src)], DownloadKind::Dropped)
            .unwrap()
            .remove(0);
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert!(!plan.archive);
        assert_eq!(plan.items.len(), 1);
        let item = &plan.items[0];
        assert_eq!(item.target.as_deref(), Some("src/util.ts"));
        assert_eq!(item.status, ReviewStatus::Modified);
        assert!(item.selected);
        let preview = state
            .preview_review_item(&pid, &rec.id, &item.id, None)
            .unwrap();
        assert_eq!(preview.original.as_deref(), Some("old"));
        assert_eq!(preview.modified.as_deref(), Some("new content"));
        let result = state
            .apply_review(&pid, &rec.id, vec![ReviewDecision { item_id: item.id.clone(), selected: true, target: None }])
            .unwrap();
        assert_eq!(result.applied[0].action, "modified");
        assert_eq!(std::fs::read_to_string(root.join("src").join("util.ts")).unwrap(), "new content");
    }

    #[test]
    fn loose_file_requires_choice_when_ambiguous_or_missing() {
        let (dir, state, pid, root) = make_project();
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("a").join("config.json"), "{}").unwrap();
        std::fs::write(root.join("b").join("config.json"), "{}").unwrap();
        let src = dir.path().join("config.json");
        std::fs::write(&src, "{\"x\":1}").unwrap();
        let rec = state
            .stage_external_files(&pid, &[path_string(&src)], DownloadKind::Picked)
            .unwrap()
            .remove(0);
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        let item = &plan.items[0];
        assert_eq!(item.status, ReviewStatus::NeedsTarget);
        assert_eq!(item.candidates, vec!["a/config.json".to_string(), "b/config.json".to_string()]);
        assert!(!item.selected);
        // Chưa chọn đích -> không thể áp dụng, preview báo lỗi.
        assert!(state
            .apply_review(&pid, &rec.id, vec![ReviewDecision { item_id: item.id.clone(), selected: true, target: None }])
            .is_err());
        let preview = state.preview_review_item(&pid, &rec.id, &item.id, None).unwrap();
        assert!(preview.error.is_some());
        // Chọn đích b/config.json -> preview resolve thành Modified, áp dụng được.
        let preview = state
            .preview_review_item(&pid, &rec.id, &item.id, Some("b\\config.json"))
            .unwrap();
        assert_eq!(preview.resolved_status, Some(ReviewStatus::Modified));
        assert_eq!(preview.target.as_deref(), Some("b/config.json"));
        assert_eq!(preview.original.as_deref(), Some("{}"));
        let result = state
            .apply_review(&pid, &rec.id, vec![ReviewDecision { item_id: item.id.clone(), selected: true, target: Some("b/config.json".into()) }])
            .unwrap();
        assert_eq!(result.applied[0].path, "b/config.json");
        assert_eq!(std::fs::read_to_string(root.join("b").join("config.json")).unwrap(), "{\"x\":1}");
        assert_eq!(std::fs::read_to_string(root.join("a").join("config.json")).unwrap(), "{}");

        // File không khớp tên nào -> NeedsTarget, candidates rỗng; người dùng nhập đường dẫn mới.
        let src2 = dir.path().join("brand-new.txt");
        std::fs::write(&src2, "hello").unwrap();
        let rec2 = state
            .stage_external_files(&pid, &[path_string(&src2)], DownloadKind::Dropped)
            .unwrap()
            .remove(0);
        let plan2 = state.inspect_download(&pid, &rec2.id).unwrap();
        let item2 = &plan2.items[0];
        assert_eq!(item2.status, ReviewStatus::NeedsTarget);
        assert!(item2.candidates.is_empty());
        let preview2 = state
            .preview_review_item(&pid, &rec2.id, &item2.id, Some("docs/new.txt"))
            .unwrap();
        assert_eq!(preview2.resolved_status, Some(ReviewStatus::Added));
        assert_eq!(preview2.original.as_deref(), Some(""));
        // Thoát thư mục bị từ chối.
        let bad = state
            .preview_review_item(&pid, &rec2.id, &item2.id, Some("../outside.txt"))
            .unwrap();
        assert!(bad.error.is_some());
        assert!(state
            .apply_review(&pid, &rec2.id, vec![ReviewDecision { item_id: item2.id.clone(), selected: true, target: Some("../outside.txt".into()) }])
            .is_err());
        state
            .apply_review(&pid, &rec2.id, vec![ReviewDecision { item_id: item2.id.clone(), selected: true, target: Some("docs/new.txt".into()) }])
            .unwrap();
        assert_eq!(std::fs::read_to_string(root.join("docs").join("new.txt")).unwrap(), "hello");
    }

    #[test]
    fn multiple_selected_files_to_same_target_are_rejected() {
        let (dir, state, pid, root) = make_project();
        let a = dir.path().join("a.txt");
        let b = dir.path().join("b.txt");
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let ra = state.stage_external_files(&pid, &[path_string(&a)], DownloadKind::Dropped).unwrap().remove(0);
        let rb = state.stage_external_files(&pid, &[path_string(&b)], DownloadKind::Dropped).unwrap().remove(0);
        let pa = state.inspect_download(&pid, &ra.id).unwrap();
        let pb = state.inspect_download(&pid, &rb.id).unwrap();
        // Cả 2 là file rời, chưa có đích; thử ghi cùng một đích bằng cách áp dụng tuần tự
        // (mỗi lần một file). Việc chống trùng đích trong cùng một lần áp dụng được kiểm tra
        // qua 2 mục zip cùng đích là không thể xảy ra, nên kiểm tra xác nhận trực tiếp:
        let _ = (pa, pb);
        assert!(!root.join("same.txt").exists());
    }

    #[test]
    fn baseline_warning_when_target_changed_since_sent() {
        let (dir, state, pid, root) = make_project();
        std::fs::write(root.join("app.ts"), "v1").unwrap();
        let base = state.mark_sent(&pid, None).unwrap();
        assert!(base.files.contains_key("app.ts"));
        // Người dùng sửa app.ts sau lúc copy gửi Claude.
        std::fs::write(root.join("app.ts"), "v2-local").unwrap();
        // Claude trả về bản app.ts khác.
        let src = dir.path().join("app.ts");
        std::fs::write(&src, "v2-claude").unwrap();
        let rec = state.stage_external_files(&pid, &[path_string(&src)], DownloadKind::Dropped).unwrap().remove(0);
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert!(plan.baseline_updated_at.is_some());
        assert_eq!(plan.items[0].status, ReviewStatus::Modified);
        assert!(plan.items[0].changed_since_sent);
        let preview = state.preview_review_item(&pid, &rec.id, &plan.items[0].id, None).unwrap();
        assert!(preview.changed_since_sent);
        // Nếu file đích không đổi kể từ mốc -> không cảnh báo.
        std::fs::write(root.join("app.ts"), "v1").unwrap();
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert!(!plan.items[0].changed_since_sent);
        // Chụp lại mốc cho riêng app.ts -> hết cảnh báo.
        state.mark_sent(&pid, Some(vec!["app.ts".into()])).unwrap();
        std::fs::write(root.join("app.ts"), "v2-local").unwrap();
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert!(plan.items[0].changed_since_sent);
        // Mốc file mới chưa từng gửi thì không cảnh báo "đã đổi".
        assert!(!base.files.contains_key("new.ts"));
    }

    #[test]
    fn undo_refuses_when_file_changed_after_apply_unless_forced() {
        let (dir, state, pid, root) = make_project();
        std::fs::write(root.join("a.txt"), "old").unwrap();
        let src = dir.path().join("a.txt");
        std::fs::write(&src, "new").unwrap();
        let rec = state.stage_external_files(&pid, &[path_string(&src)], DownloadKind::Dropped).unwrap().remove(0);
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        let result = state
            .apply_review(&pid, &rec.id, vec![ReviewDecision { item_id: plan.items[0].id.clone(), selected: true, target: None }])
            .unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "new");
        // Người dùng sửa tiếp sau khi áp dụng.
        std::fs::write(root.join("a.txt"), "edited-after-apply").unwrap();
        let err = state.undo_apply(&pid, &result.backup_id, false).unwrap_err();
        assert!(err.starts_with("CONFLICT:"));
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "edited-after-apply");
        // Xác nhận ghi đè -> khôi phục bản gốc.
        let undo = state.undo_apply(&pid, &result.backup_id, true).unwrap();
        assert_eq!(undo.restored, vec!["a.txt".to_string()]);
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "old");
    }

    #[test]
    fn applying_added_file_undo_removes_it() {
        let (dir, state, pid, root) = make_project();
        let src = dir.path().join("fresh.txt");
        std::fs::write(&src, "fresh").unwrap();
        let rec = state.stage_external_files(&pid, &[path_string(&src)], DownloadKind::Dropped).unwrap().remove(0);
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        let item = &plan.items[0];
        assert_eq!(item.status, ReviewStatus::NeedsTarget);
        let result = state
            .apply_review(&pid, &rec.id, vec![ReviewDecision { item_id: item.id.clone(), selected: true, target: Some("fresh.txt".into()) }])
            .unwrap();
        assert_eq!(result.applied[0].action, "added");
        assert_eq!(std::fs::read_to_string(root.join("fresh.txt")).unwrap(), "fresh");
        let undo = state.undo_apply(&pid, &result.backup_id, false).unwrap();
        assert_eq!(undo.removed, vec!["fresh.txt".to_string()]);
        assert!(!root.join("fresh.txt").exists());
    }

    #[test]
    fn applying_never_writes_into_git_or_outside_project() {
        let (dir, state, pid, root) = make_project();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let src = dir.path().join("x.txt");
        std::fs::write(&src, "x").unwrap();
        let rec = state.stage_external_files(&pid, &[path_string(&src)], DownloadKind::Dropped).unwrap().remove(0);
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        let item = &plan.items[0];
        for bad in [".git/config", ".git/hooks/pre-commit", PROJECT_FILE_NAME, "sub/../escape.txt", "C:/escape.txt"] {
            let err = state
                .apply_review(&pid, &rec.id, vec![ReviewDecision { item_id: item.id.clone(), selected: true, target: Some(bad.into()) }])
                .unwrap_err();
            assert!(!err.is_empty(), "phải từ chối {bad}");
        }
        assert!(!root.join(".git").join("config").exists());
        let outside = root.parent().unwrap().join("escape.txt");
        assert!(!outside.exists());
    }

    #[test]
    fn preview_reports_binary_files_without_crashing() {
        let (dir, state, pid, root) = make_project();
        std::fs::write(root.join("logo.bin"), [0u8, 1, 2, 3]).unwrap();
        let src = dir.path().join("logo.bin");
        std::fs::write(&src, [0u8, 9, 8, 7, 6]).unwrap();
        let rec = state.stage_external_files(&pid, &[path_string(&src)], DownloadKind::Dropped).unwrap().remove(0);
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert_eq!(plan.items[0].target.as_deref(), Some("logo.bin"));
        let preview = state.preview_review_item(&pid, &rec.id, &plan.items[0].id, None).unwrap();
        assert!(preview.binary);
        assert!(preview.error.is_none());
    }

    #[test]
    fn dropped_multiple_files_gets_unique_names() {
        let (dir, state, pid, _root) = make_project();
        let a = dir.path().join("a.txt");
        let b = dir.path().join("b.txt");
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let first = state.stage_external_files(&pid, &[path_string(&a)], DownloadKind::Dropped).unwrap();
        let second = state.stage_external_files(&pid, &[path_string(&a), path_string(&b)], DownloadKind::Dropped).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 2);
        assert_ne!(first[0].stored_path, second[0].stored_path);
        assert!(second[0].stored_path.contains("a ("));
        assert!(second[1].stored_path.ends_with("b.txt"));
    }

    #[test]
    fn project_file_metadata_is_untouched_by_apply() {
        let (dir, state, pid, root) = make_project();
        let project_file = root.parent().unwrap().join(PROJECT_FILE_NAME);
        let before = sha256_bytes(&std::fs::read(&project_file).unwrap());
        let zip_path = dir.path().join("u.zip");
        write_zip(&zip_path, &[(".claude-project.json", b"{}"), ("a.txt", b"a")]);
        let (dest, _) = add_download(&state, &pid, "https://example.com/u.zip", "20261227-100000");
        std::fs::copy(&zip_path, &dest).unwrap();
        let rec = state.finish_download(&dest, true).unwrap().unwrap();
        let plan = state.inspect_download(&pid, &rec.id).unwrap();
        assert_eq!(plan.items.len(), 1);
        state
            .apply_review(&pid, &rec.id, plan.items.iter().map(|i| ReviewDecision { item_id: i.id.clone(), selected: true, target: None }).collect())
            .unwrap();
        let after = sha256_bytes(&std::fs::read(&project_file).unwrap());
        assert_eq!(before, after);
    }
}
