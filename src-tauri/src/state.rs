use crate::claude::ClaudeState;
use crate::download::StoredPlan;
use crate::paths::PROJECT_FILE_NAME;
use crate::terminal::TerminalHandle;
use crate::util::{
    ensure_dir, new_id, now_iso, path_string, read_json_optional, write_json_atomic, AppResult,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const PROJECT_FORMAT: &str = "claude-project-desk";
pub const PROJECT_VERSION: u32 = 1;
pub const DEFAULT_PROFILE_NAME: &str = "Cá nhân";

// ---------------------------------------------------------------------------
// Project file (portable JSON, no secrets, relative paths)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProjectProfileRef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub chat_url: Option<String>,
}

fn default_source_root() -> String {
    ".".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectFile {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_source_root")]
    pub source_root: String,
    #[serde(default)]
    pub pinned: bool,
    // File cũ có thể thiếu ngày: khi hiển thị sẽ lấy ngày tạo thư mục dự án.
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub profiles: Vec<ProjectProfileRef>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProjectView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source_root: String,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
    pub profiles: Vec<ProjectProfileRef>,
    pub file_path: String,
    pub source_path: String,
    pub active_profile_id: Option<String>,
}

pub fn read_project_file(path: &Path) -> AppResult<ProjectFile> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("Không đọc được file project {}: {}", path.display(), e))?;
    let file: ProjectFile = serde_json::from_slice(&bytes)
        .map_err(|e| format!("File project {} không hợp lệ: {}", path.display(), e))?;
    validate_project_file(&file)?;
    Ok(file)
}

pub fn is_safe_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn validate_project_file(file: &ProjectFile) -> AppResult<()> {
    if file.format != PROJECT_FORMAT {
        return Err(format!(
            "Không phải file project của Claude Project Desk (format='{}').",
            file.format
        ));
    }
    if file.version != PROJECT_VERSION {
        return Err(format!(
            "Phiên bản file project {} chưa được hỗ trợ (hiện hỗ trợ {}).",
            file.version, PROJECT_VERSION
        ));
    }
    if file.id.trim().is_empty() {
        return Err("File project thiếu id.".into());
    }
    if !is_safe_id(&file.id) {
        return Err("File project có id không hợp lệ (chỉ cho phép chữ, số, '-' và '_').".into());
    }
    if file.name.trim().is_empty() {
        return Err("File project thiếu tên.".into());
    }
    if file.source_root != "." && file.source_root != crate::layout::SOURCE_DIR {
        return Err("File project chỉ hỗ trợ source_root='.' hoặc 'source'.".into());
    }
    for profile in &file.profiles {
        if profile.id.trim().is_empty() {
            return Err("File project có profile thiếu id.".into());
        }
        if !is_safe_id(&profile.id) {
            return Err(format!(
                "File project có profile id không hợp lệ: '{}'.",
                profile.id
            ));
        }
    }
    Ok(())
}

pub fn write_project_file(path: &Path, file: &ProjectFile) -> AppResult<()> {
    validate_project_file(file)?;
    write_json_atomic(path, file)
}

pub fn new_project_file(id: String, name: String, now: String) -> ProjectFile {
    ProjectFile {
        format: PROJECT_FORMAT.to_string(),
        version: PROJECT_VERSION,
        id,
        name,
        description: String::new(),
        source_root: ".".to_string(),
        pinned: false,
        created_at: now.clone(),
        updated_at: now,
        profiles: Vec::new(),
    }
}

pub fn project_root_from_file(file_path: &Path) -> AppResult<PathBuf> {
    let parent = file_path
        .parent()
        .ok_or_else(|| format!("File project {} không có thư mục cha.", file_path.display()))?;
    let root = match read_project_file(file_path)?.source_root.as_str() {
        crate::layout::SOURCE_DIR => parent.join(crate::layout::SOURCE_DIR),
        _ => parent.to_path_buf(),
    };
    dunce::canonicalize(&root)
        .map_err(|e| format!("Không truy cập được thư mục source {}: {}", root.display(), e))
}

/// Thêm file project vào `.git/info/exclude` (cục bộ, không commit, không đẩy lên repo).
pub fn ensure_project_file_excluded(root: &Path, file_name: &str) -> AppResult<()> {
    let git_dir = root.join(".git");
    if !git_dir.is_dir() {
        return Ok(());
    }
    let info_dir = git_dir.join("info");
    ensure_dir(&info_dir)?;
    let exclude = info_dir.join("exclude");
    let existing = std::fs::read_to_string(&exclude).unwrap_or_default();
    let already = existing.lines().any(|line| {
        let line = line.trim();
        line == file_name || line == format!("/{}", file_name)
    });
    if already {
        return Ok(());
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str("# Claude Project Desk — file project cục bộ, không commit\n");
    updated.push_str(file_name);
    updated.push('\n');
    write_json_atomic_raw(&exclude, updated.as_bytes())
}

fn write_json_atomic_raw(path: &Path, bytes: &[u8]) -> AppResult<()> {
    crate::util::write_atomic(path, bytes)
}

// ---------------------------------------------------------------------------
// Local (machine-specific) data
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct LibraryEntry {
    pub id: String,
    pub file_path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Library {
    #[serde(default)]
    pub entries: Vec<LibraryEntry>,
    #[serde(default)]
    pub active_project_id: Option<String>,
    #[serde(default)]
    pub active_profile_by_project: HashMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub data_dir: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Settings {
    #[serde(default)]
    pub downloads_root: Option<String>,
    #[serde(default)]
    pub open_last_project: bool,
    /// None = mặc định (tự mở).
    #[serde(default)]
    pub auto_open_claude: Option<bool>,
    #[serde(default)]
    pub projects_folder: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GithubAccount {
    pub id: String,
    pub login: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub github_id: u64,
    pub created_at: String,
    /// Tên/email ghi vào commit; để trống thì suy ra từ tài khoản.
    #[serde(default)]
    pub commit_name: Option<String>,
    #[serde(default)]
    pub commit_email: Option<String>,
}

impl GithubAccount {
    /// Email noreply theo id giúp GitHub gán commit đúng tài khoản mà không lộ email thật.
    pub fn default_email(&self) -> String {
        format!("{}+{}@users.noreply.github.com", self.github_id, self.login)
    }

    pub fn identity(&self) -> (String, String) {
        (
            self.commit_name.clone().unwrap_or_else(|| self.login.clone()),
            self.commit_email.clone().unwrap_or_else(|| self.default_email()),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct GithubStore {
    #[serde(default)]
    pub accounts: Vec<GithubAccount>,
    #[serde(default)]
    pub active_account_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Baseline {
    pub project_id: String,
    pub updated_at: String,
    #[serde(default)]
    pub files: HashMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DownloadKind {
    Download,
    Dropped,
    Picked,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Pending,
    Completed,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub id: String,
    pub project_id: String,
    pub project_name: String,
    pub original_name: String,
    pub stored_path: String,
    #[serde(default)]
    pub size: u64,
    pub kind: DownloadKind,
    pub status: DownloadStatus,
    #[serde(default)]
    pub error: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub completed_at: Option<String>,
    #[serde(default)]
    pub applied_at: Option<String>,
    #[serde(default)]
    pub last_backup_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Bootstrap {
    pub projects: Vec<ProjectView>,
    pub profiles: Vec<Profile>,
    pub settings: Settings,
    pub downloads_root_effective: String,
    pub github: GithubStore,
    pub downloads: Vec<DownloadRecord>,
    pub active_project_id: Option<String>,
    pub version: String,
    pub app_data_dir: String,
}

#[derive(Clone, Debug)]
pub struct ProjectContext {
    pub file: ProjectFile,
    pub file_path: PathBuf,
    pub root: PathBuf,
    pub active_profile_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Application state
// ---------------------------------------------------------------------------

pub struct Inner {
    pub library: Library,
    pub profiles: Vec<Profile>,
    pub settings: Settings,
    pub github: GithubStore,
    pub downloads: Vec<DownloadRecord>,
    pub baselines: HashMap<String, Baseline>,
}

pub struct AppState {
    pub app_data_dir: PathBuf,
    pub default_downloads_dir: PathBuf,
    pub inner: Mutex<Inner>,
    pub claude: Mutex<ClaudeState>,
    /// Khóa thao tác cửa sổ Claude; được thay mới khi một lệnh bị kẹt.
    pub claude_op: Mutex<std::sync::Arc<Mutex<()>>>,
    pub apply_op: Mutex<()>,
    pub terminals: Mutex<HashMap<String, TerminalHandle>>,
    pub review_cache: Mutex<HashMap<String, StoredPlan>>,
    pub http: reqwest::Client,
}

impl Inner {
    pub fn save_library(&self, data: &Path) -> AppResult<()> {
        write_json_atomic(&data.join("library.json"), &self.library)
    }
    pub fn save_profiles(&self, data: &Path) -> AppResult<()> {
        write_json_atomic(&data.join("profiles.json"), &self.profiles)
    }
    pub fn save_settings(&self, data: &Path) -> AppResult<()> {
        write_json_atomic(&data.join("settings.json"), &self.settings)
    }
    pub fn save_github(&self, data: &Path) -> AppResult<()> {
        write_json_atomic(&data.join("github_accounts.json"), &self.github)
    }
    pub fn save_downloads(&self, data: &Path) -> AppResult<()> {
        write_json_atomic(&data.join("download-history.json"), &self.downloads)
    }
    pub fn save_baselines(&self, data: &Path) -> AppResult<()> {
        write_json_atomic(&data.join("baselines.json"), &self.baselines)
    }
}

pub fn active_profile_for(library: &Library, file: &ProjectFile) -> Option<String> {
    if let Some(preferred) = library.active_profile_by_project.get(&file.id) {
        if file.profiles.iter().any(|p| &p.id == preferred) {
            return Some(preferred.clone());
        }
    }
    file.profiles.first().map(|p| p.id.clone())
}

fn folder_created_at(file_path: &Path) -> String {
    file_path
        .parent()
        .and_then(|dir| std::fs::metadata(dir).ok())
        .and_then(|meta| meta.created().or_else(|_| meta.modified()).ok())
        .map(|time| {
            chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        })
        .unwrap_or_default()
}

pub fn make_project_view(
    library: &Library,
    file: ProjectFile,
    file_path: &Path,
) -> ProjectView {
    let source_path = project_root_from_file(file_path)
        .map(|p| path_string(&p))
        .unwrap_or_else(|_| {
            file_path
                .parent()
                .map(path_string)
                .unwrap_or_default()
        });
    let active_profile_id = active_profile_for(library, &file);
    ProjectView {
        id: file.id,
        name: file.name,
        description: file.description,
        source_root: file.source_root,
        pinned: file.pinned,
        created_at: if file.created_at.is_empty() {
            folder_created_at(file_path)
        } else {
            file.created_at
        },
        updated_at: file.updated_at,
        profiles: file.profiles,
        file_path: path_string(file_path),
        source_path,
        active_profile_id,
    }
}

impl AppState {
    pub fn load(app_data_dir: &Path) -> AppResult<Self> {
        ensure_dir(app_data_dir)?;
        let default_downloads_dir = app_data_dir.join("downloads");
        ensure_dir(&default_downloads_dir)?;
        ensure_dir(&app_data_dir.join("webview-profiles"))?;
        ensure_dir(&app_data_dir.join("backups"))?;
        ensure_dir(&app_data_dir.join("staging"))?;
        ensure_dir(&app_data_dir.join("bin"))?;

        // Profiles: seed a default local profile on first launch.
        let mut profiles: Vec<Profile> = read_json_optional(&app_data_dir.join("profiles.json"))?
            .unwrap_or_default();
        let mut profiles_dirty = false;
        if profiles.is_empty() {
            let id = new_id();
            let profile = Profile {
                data_dir: path_string(&app_data_dir.join("webview-profiles").join(&id)),
                id,
                name: DEFAULT_PROFILE_NAME.to_string(),
                created_at: now_iso(),
            };
            ensure_dir(Path::new(&profile.data_dir))?;
            profiles.push(profile);
            profiles_dirty = true;
        }
        for profile in &profiles {
            ensure_dir(Path::new(&profile.data_dir))?;
        }

        let mut library: Library = read_json_optional(&app_data_dir.join("library.json"))?
            .unwrap_or_default();
        for entry in &library.entries {
            crate::layout::recover(Path::new(&entry.file_path));
        }
        let original_len = library.entries.len();
        library.entries.retain(|entry| {
            let path = Path::new(&entry.file_path);
            path.is_file() && read_project_file(path).is_ok()
        });
        let mut library_dirty = library.entries.len() != original_len;
        let valid_ids: std::collections::HashSet<String> = library
            .entries
            .iter()
            .map(|entry| entry.id.clone())
            .collect();
        library
            .active_profile_by_project
            .retain(|project_id, _| valid_ids.contains(project_id));
        match &library.active_project_id {
            Some(active) if valid_ids.contains(active) => {}
            Some(_) => {
                library.active_project_id = library.entries.first().map(|entry| entry.id.clone());
                library_dirty = true;
            }
            None => {
                if let Some(first) = library.entries.first() {
                    library.active_project_id = Some(first.id.clone());
                    library_dirty = true;
                }
            }
        }

        let settings: Settings = read_json_optional(&app_data_dir.join("settings.json"))?
            .unwrap_or_default();
        let github: GithubStore =
            read_json_optional(&app_data_dir.join("github_accounts.json"))?.unwrap_or_default();
        let mut downloads: Vec<DownloadRecord> =
            read_json_optional(&app_data_dir.join("download-history.json"))?.unwrap_or_default();
        let mut downloads_dirty = false;
        // A download that was still pending when the app was closed can never finish now.
        for record in &mut downloads {
            if record.status == DownloadStatus::Pending {
                record.status = DownloadStatus::Failed;
                record.error = Some("Ứng dụng đã đóng khi đang tải.".to_string());
                downloads_dirty = true;
            }
        }
        let baselines: HashMap<String, Baseline> =
            read_json_optional(&app_data_dir.join("baselines.json"))?.unwrap_or_default();

        let inner = Inner {
            library,
            profiles,
            settings,
            github,
            downloads,
            baselines,
        };
        if profiles_dirty {
            inner.save_profiles(app_data_dir)?;
        }
        if library_dirty {
            inner.save_library(app_data_dir)?;
        }
        if downloads_dirty {
            inner.save_downloads(app_data_dir)?;
        }

        let http = reqwest::Client::builder()
            .user_agent(format!("Claude-Project-Desk/{}", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(45))
            .build()
            .map_err(|e| format!("Không khởi tạo được HTTP client: {}", e))?;

        Ok(Self {
            app_data_dir: app_data_dir.to_path_buf(),
            default_downloads_dir,
            inner: Mutex::new(inner),
            claude: Mutex::new(ClaudeState::default()),
            claude_op: Mutex::new(Default::default()),
            apply_op: Mutex::new(()),
            terminals: Mutex::new(HashMap::new()),
            review_cache: Mutex::new(HashMap::new()),
            http,
        })
    }

    pub fn lock_inner(&self) -> AppResult<std::sync::MutexGuard<'_, Inner>> {
        self.inner
            .lock()
            .map_err(|_| "Trạng thái ứng dụng bị khóa ngoài ý muốn.".to_string())
    }

    pub fn bootstrap(&self) -> AppResult<Bootstrap> {
        let inner = self.lock_inner()?;
        let mut projects = Vec::new();
        for entry in &inner.library.entries {
            let path = Path::new(&entry.file_path);
            if let Ok(file) = read_project_file(path) {
                projects.push(make_project_view(&inner.library, file, path));
            }
        }
        projects.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let mut downloads = inner.downloads.clone();
        downloads.reverse();
        let downloads_root_effective = inner
            .settings
            .downloads_root
            .clone()
            .unwrap_or_else(|| path_string(&self.default_downloads_dir));
        Ok(Bootstrap {
            projects,
            profiles: inner.profiles.clone(),
            settings: inner.settings.clone(),
            downloads_root_effective,
            github: inner.github.clone(),
            downloads,
            active_project_id: inner.library.active_project_id.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            app_data_dir: path_string(&self.app_data_dir),
        })
    }

    pub fn project_context(&self, project_id: &str) -> AppResult<ProjectContext> {
        let inner = self.lock_inner()?;
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .ok_or_else(|| format!("Không tìm thấy dự án '{}'.", project_id))?;
        let file_path = PathBuf::from(&entry.file_path);
        let file = read_project_file(&file_path)?;
        let root = project_root_from_file(&file_path)?;
        let active_profile_id = active_profile_for(&inner.library, &file);
        if let Some(pref) = file.profiles.iter().find(|p| Some(&p.id) == active_profile_id.as_ref()) {
            let _ = pref;
        }
        Ok(ProjectContext {
            file,
            file_path,
            root,
            active_profile_id,
        })
    }

    pub fn project_file_path(&self, project_id: &str) -> AppResult<PathBuf> {
        let inner = self.lock_inner()?;
        inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .map(|entry| PathBuf::from(&entry.file_path))
            .ok_or_else(|| format!("Không tìm thấy dự án '{}'.", project_id))
    }

    pub fn write_project_by_id(&self, inner: &mut Inner, file: &mut ProjectFile) -> AppResult<()> {
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == file.id)
            .cloned()
            .ok_or_else(|| format!("Không tìm thấy dự án '{}'.", file.id))?;
        file.updated_at = now_iso();
        write_project_file(Path::new(&entry.file_path), file)?;
        if let Some(entry) = inner.library.entries.iter().find(|e| e.id == file.id) {
            if entry.file_path.is_empty() {
                return Err("Đường dẫn file project rỗng.".into());
            }
        }
        Ok(())
    }

    pub fn file_project_name(file_path: &Path) -> String {
        file_path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| PROJECT_FILE_NAME.to_string())
    }
}
