use crate::state::{AppState, Settings};
use crate::util::{ensure_dir, path_string, AppResult};
use std::path::PathBuf;

impl AppState {
    /// Đổi thư mục gốc tải xuống. Không cho đặt bên trong source của bất kỳ dự án nào.
    pub fn set_downloads_root(&self, path: Option<String>) -> AppResult<Settings> {
        let mut inner = self.lock_inner()?;
        let new_value = match path {
            None => None,
            Some(raw) if raw.trim().is_empty() => None,
            Some(raw) => {
                let candidate = PathBuf::from(raw.trim());
                if !candidate.is_absolute() {
                    return Err("Thư mục tải xuống phải là đường dẫn tuyệt đối.".into());
                }
                if candidate.exists() && !candidate.is_dir() {
                    return Err("Đường dẫn tải xuống đang là một file, không phải thư mục.".into());
                }
                ensure_dir(&candidate)?;
                let canon = dunce::canonicalize(&candidate)
                    .map_err(|e| format!("Không truy cập được thư mục tải xuống: {}", e))?;

                for entry in &inner.library.entries {
                    let path = PathBuf::from(&entry.file_path);
                    if let Ok(file) = crate::state::read_project_file(&path) {
                        if let Ok(root) = crate::state::project_root_from_file(&path) {
                            if canon.starts_with(&root) {
                                return Err(format!(
                                    "Không thể đặt thư mục tải xuống bên trong source của dự án '{}'. Hãy chọn thư mục khác.",
                                    file.name
                                ));
                            }
                        }
                    }
                }
                Some(path_string(&canon))
            }
        };
        inner.settings.downloads_root = new_value;
        inner.save_settings(&self.app_data_dir)?;
        Ok(inner.settings.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_root_defaults_and_can_be_changed_outside_sources() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load(&dir.path().join("appdata")).unwrap();
        let projects = dir.path().join("projects");
        std::fs::create_dir_all(&projects).unwrap();
        let view = state
            .create_project("Demo", &path_string(&projects), None)
            .unwrap();

        // Bên trong source -> từ chối
        let inside = PathBuf::from(&view.source_path).join("dl");
        let err = state.set_downloads_root(Some(path_string(&inside))).unwrap_err();
        assert!(err.contains("bên trong source"));
        assert!(state.bootstrap().unwrap().settings.downloads_root.is_none());

        // Ngoài source -> chấp nhận
        let outside = dir.path().join("my-downloads");
        let settings = state.set_downloads_root(Some(path_string(&outside))).unwrap();
        assert!(settings.downloads_root.is_some());
        assert!(outside.is_dir());
        let boot = state.bootstrap().unwrap();
        assert_eq!(boot.downloads_root_effective, path_string(&dunce::canonicalize(&outside).unwrap()));

        // Reset về mặc định
        let settings = state.set_downloads_root(None).unwrap();
        assert!(settings.downloads_root.is_none());
    }

    #[test]
    fn relative_downloads_root_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load(dir.path()).unwrap();
        assert!(state.set_downloads_root(Some("downloads".into())).is_err());
    }
}
