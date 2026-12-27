use crate::state::{AppState, Profile};
use crate::util::{ensure_dir, new_id, now_iso, path_string, AppResult};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize)]
pub struct DeleteProfileResult {
    pub profile_id: String,
    pub data_removed: bool,
    pub warning: Option<String>,
}

fn validate_profile_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Tên profile không được để trống.".into());
    }
    if name.chars().count() > 60 {
        return Err("Tên profile quá dài (tối đa 60 ký tự).".into());
    }
    Ok(name.to_string())
}

impl AppState {
    pub fn create_profile(&self, name: &str) -> AppResult<Profile> {
        let name = validate_profile_name(name)?;
        let mut inner = self.lock_inner()?;
        let profile = Profile {
            id: new_id(),
            name,
            data_dir: String::new(),
            created_at: now_iso(),
        };
        let profile = Profile {
            data_dir: path_string(&self.app_data_dir.join("webview-profiles").join(&profile.id)),
            ..profile
        };
        ensure_dir(std::path::Path::new(&profile.data_dir))?;
        inner.profiles.push(profile.clone());
        inner.save_profiles(&self.app_data_dir)?;
        Ok(profile)
    }

    pub fn rename_profile(&self, profile_id: &str, new_name: &str) -> AppResult<Profile> {
        let new_name = validate_profile_name(new_name)?;
        let mut inner = self.lock_inner()?;
        let updated = {
            let profile = inner
                .profiles
                .iter_mut()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| "Không tìm thấy profile trình duyệt.".to_string())?;
            if profile.name == new_name {
                return Ok(profile.clone());
            }
            profile.name = new_name.clone();
            profile.clone()
        };
        // Cập nhật tên hiển thị trong mọi project đang liên kết.
        for entry in inner.library.entries.clone() {
            let path = PathBuf::from(&entry.file_path);
            if let Ok(mut file) = crate::state::read_project_file(&path) {
                let mut changed = false;
                for pref in file.profiles.iter_mut() {
                    if pref.id == profile_id && pref.name != new_name {
                        pref.name = new_name.clone();
                        changed = true;
                    }
                }
                if changed {
                    file.updated_at = now_iso();
                    crate::state::write_project_file(&path, &file)?;
                }
            }
        }
        inner.save_profiles(&self.app_data_dir)?;
        Ok(updated)
    }

    /// Gỡ profile khỏi registry + mọi project, rồi xóa thư mục dữ liệu WebView2 của profile.
    /// Lệnh gọi hàm này phải đóng cửa sổ Claude đang dùng profile trước.
    pub fn delete_profile(&self, profile_id: &str) -> AppResult<DeleteProfileResult> {
        let mut inner = self.lock_inner()?;
        let index = inner
            .profiles
            .iter()
            .position(|p| p.id == profile_id)
            .ok_or_else(|| "Không tìm thấy profile trình duyệt.".to_string())?;
        let profile = inner.profiles.remove(index);
        for entry in inner.library.entries.clone() {
            let path = PathBuf::from(&entry.file_path);
            if let Ok(mut file) = crate::state::read_project_file(&path) {
                let before = file.profiles.len();
                file.profiles.retain(|p| p.id != profile_id);
                if file.profiles.len() != before {
                    file.updated_at = now_iso();
                    crate::state::write_project_file(&path, &file)?;
                }
            }
            if inner
                .library
                .active_profile_by_project
                .get(&entry.id)
                .map(|id| id == profile_id)
                .unwrap_or(false)
            {
                inner.library.active_profile_by_project.remove(&entry.id);
            }
        }
        inner.save_library(&self.app_data_dir)?;
        inner.save_profiles(&self.app_data_dir)?;
        drop(inner);

        let mut data_removed = false;
        let mut warning = None;
        let data_dir = PathBuf::from(&profile.data_dir);
        let profiles_root = self.app_data_dir.join("webview-profiles");
        let safe_root = dunce::canonicalize(&profiles_root).unwrap_or(profiles_root);
        let safe_dir = if data_dir.exists() {
            dunce::canonicalize(&data_dir).unwrap_or_else(|_| data_dir.clone())
        } else {
            data_dir.clone()
        };
        if safe_dir.starts_with(&safe_root) {
            // WebView2 có thể cần vài trăm ms để nhả file sau khi cửa sổ Claude bị hủy.
            for attempt in 0..8 {
                if !data_dir.exists() {
                    data_removed = true;
                    break;
                }
                match std::fs::remove_dir_all(&data_dir) {
                    Ok(_) => {
                        data_removed = true;
                        break;
                    }
                    Err(e) => {
                        if attempt == 7 {
                            warning = Some(format!(
                                "Đã gỡ profile nhưng chưa xóa được thư mục dữ liệu ({}). Hãy đóng ứng dụng rồi xóa thủ công nếu cần: {}",
                                e,
                                data_dir.display()
                            ));
                        } else {
                            std::thread::sleep(std::time::Duration::from_millis(180));
                        }
                    }
                }
            }
        } else {
            warning = Some("Thư mục dữ liệu profile nằm ngoài vùng dữ liệu ứng dụng; không tự động xóa.".into());
        }
        Ok(DeleteProfileResult {
            profile_id: profile_id.to_string(),
            data_removed,
            warning,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::PROJECT_FILE_NAME;
    use crate::state::read_project_file;

    fn setup() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load(dir.path()).unwrap();
        (dir, state)
    }

    #[test]
    fn profiles_have_distinct_data_directories() {
        let (_dir, state) = setup();
        let a = state.create_profile("Cá nhân 2").unwrap();
        let b = state.create_profile("Công việc").unwrap();
        assert_ne!(a.data_dir, b.data_dir);
        assert!(std::path::Path::new(&a.data_dir).is_dir());
        assert!(std::path::Path::new(&b.data_dir).is_dir());
    }

    #[test]
    fn rename_profile_updates_projects() {
        let (_dir, state) = setup();
        let parent = tempfile::tempdir().unwrap();
        let view = state
            .create_project("Demo", &path_string(parent.path()), None)
            .unwrap();
        let pid = view.profiles[0].id.clone();
        state.rename_profile(&pid, "Việc mới").unwrap();
        let file = read_project_file(std::path::Path::new(&view.file_path)).unwrap();
        assert_eq!(file.profiles[0].name, "Việc mới");
    }

    #[test]
    fn delete_profile_removes_links_and_data_dir() {
        let (_dir, state) = setup();
        let parent = tempfile::tempdir().unwrap();
        let second = state.create_profile("Tạm").unwrap();
        let view = state
            .create_project("Demo", &path_string(parent.path()), Some(&second.id))
            .unwrap();
        let result = state.delete_profile(&second.id).unwrap();
        assert!(result.data_removed);
        assert!(!std::path::Path::new(&second.data_dir).exists());
        let file = read_project_file(std::path::Path::new(&view.file_path)).unwrap();
        assert!(file.profiles.is_empty());
        let boot = state.bootstrap().unwrap();
        assert!(boot.profiles.iter().all(|p| p.id != second.id));
        assert!(std::path::Path::new(&view.file_path).exists());
    }

    #[test]
    fn profile_name_is_required() {
        let (_dir, state) = setup();
        assert!(state.create_profile("   ").is_err());
    }
}
