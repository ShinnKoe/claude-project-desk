//! Cài đặt hệ thống và icon dự án.
use crate::state::{read_project_file, AppState, Settings};
use crate::util::AppResult;
use base64::Engine;
use std::path::{Path, PathBuf};

const ICON_TYPES: [(&str, &str); 4] =
    [("png", "image/png"), ("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("webp", "image/webp")];
const MAX_ICON: u64 = 5 * 1024 * 1024;

impl AppState {
    pub fn set_system_settings(
        &self,
        open_last_project: bool,
        auto_open_claude: bool,
        projects_folder: Option<String>,
    ) -> AppResult<Settings> {
        let folder = projects_folder.map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
        if let Some(f) = &folder {
            if !Path::new(f).is_absolute() || !Path::new(f).is_dir() {
                return Err("Thư mục chứa dự án không tồn tại.".into());
            }
        }
        let mut inner = self.lock_inner()?;
        inner.settings.open_last_project = open_last_project;
        inner.settings.auto_open_claude = Some(auto_open_claude);
        inner.settings.projects_folder = folder;
        inner.save_settings(&self.app_data_dir)?;
        Ok(inner.settings.clone())
    }

    /// Thư mục dự án (nơi có .claude-project.json).
    fn project_folder(&self, project_id: &str) -> AppResult<PathBuf> {
        let inner = self.lock_inner()?;
        let entry = inner.library.entries.iter().find(|e| e.id == project_id).ok_or("Không tìm thấy dự án.")?;
        read_project_file(Path::new(&entry.file_path))?;
        Ok(Path::new(&entry.file_path).parent().ok_or("Thiếu thư mục dự án.")?.to_path_buf())
    }

    /// Chép ảnh được chọn thành <dự án>/project-icon.<đuôi>.
    pub fn set_project_icon(&self, project_id: &str, image: &str) -> AppResult<()> {
        let source = Path::new(image);
        let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !ICON_TYPES.iter().any(|(e, _)| *e == ext) {
            return Err("Chỉ nhận ảnh PNG, JPG hoặc WEBP.".into());
        }
        let data = std::fs::metadata(source)
            .ok()
            .filter(|m| m.len() <= MAX_ICON)
            .and_then(|_| std::fs::read(source).ok())
            .ok_or("Không đọc được ảnh hoặc ảnh lớn hơn 5 MB.")?;
        let folder = self.project_folder(project_id)?;
        archive_icon(&folder, &data);
        std::fs::write(folder.join(format!("project-icon.{}", ext)), data)
            .map_err(|e| format!("Không lưu được icon: {}", e))
    }

    pub fn get_project_icon(&self, project_id: &str) -> AppResult<Option<String>> {
        let folder = self.project_folder(project_id)?;
        Ok(ICON_TYPES
            .iter()
            .find_map(|(ext, _)| data_url(&folder.join(format!("project-icon.{}", ext)))))
    }
}

fn data_url(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    let mime = ICON_TYPES.iter().find(|(e, _)| *e == ext)?.1;
    let data = std::fs::read(path).ok()?;
    Some(format!("data:{};base64,{}", mime, base64::engine::general_purpose::STANDARD.encode(data)))
}

/// Ảnh trong <dự án>/icons/, mới nhất trước (tên là thời điểm lưu, tính bằng ms).
fn history(folder: &Path) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = std::fs::read_dir(folder.join("icons"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.parse::<u128>().is_ok()))
        .collect();
    list.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    list
}

/// Chuyển icon đang dùng vào icons/ (bỏ bản trùng nội dung), giữ tối đa 10.
fn archive_icon(folder: &Path, incoming: &[u8]) {
    for (ext, _) in ICON_TYPES {
        let current = folder.join(format!("project-icon.{}", ext));
        let Ok(data) = std::fs::read(&current) else { continue };
        let known = history(folder).iter().any(|p| std::fs::read(p).ok().as_deref() == Some(&data[..]));
        if data != incoming && !known {
            let millis = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let dir = folder.join("icons");
            // Không lưu được bản cũ thì giữ nguyên file, không xóa.
            if std::fs::create_dir_all(&dir).is_err() || std::fs::copy(&current, dir.join(format!("{}.{}", millis, ext))).is_err() {
                continue;
            }
        }
        let _ = std::fs::remove_file(current);
    }
    for old in history(folder).into_iter().skip(10) {
        let _ = std::fs::remove_file(old);
    }
}

impl AppState {
    pub fn list_icon_history(&self, project_id: &str) -> AppResult<Vec<(String, String)>> {
        let folder = self.project_folder(project_id)?;
        Ok(history(&folder)
            .iter()
            .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), data_url(p)?)))
            .collect())
    }

    fn old_icon(&self, project_id: &str, name: &str) -> AppResult<PathBuf> {
        let folder = self.project_folder(project_id)?;
        history(&folder)
            .into_iter()
            .find(|p| p.file_name().is_some_and(|n| n == name))
            .ok_or_else(|| "Icon này không còn nữa.".to_string())
    }

    pub fn use_old_icon(&self, project_id: &str, name: &str) -> AppResult<()> {
        let path = self.old_icon(project_id, name)?;
        self.set_project_icon(project_id, &path.to_string_lossy())
    }

    pub fn delete_old_icon(&self, project_id: &str, name: &str) -> AppResult<()> {
        std::fs::remove_file(self.old_icon(project_id, name)?).map_err(|e| format!("Không xóa được: {}", e))
    }
}
