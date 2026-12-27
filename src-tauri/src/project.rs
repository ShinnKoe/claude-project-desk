use crate::paths::{folder_name_from_project, is_project_file_name, PROJECT_FILE_NAME};
use crate::state::{
    active_profile_for, ensure_project_file_excluded, make_project_view, new_project_file,
    project_root_from_file, read_project_file, write_project_file, AppState, LibraryEntry,
    Profile, ProjectFile, ProjectProfileRef, ProjectView,
};
use crate::util::{ensure_dir, new_id, now_iso, path_string, AppResult};
use std::path::{Path, PathBuf};

impl AppState {
    /// Thư mục gốc hiện tại cho file tải về (chưa gồm <project_id>).
    pub fn effective_download_root(&self, inner: &crate::state::Inner) -> PathBuf {
        inner
            .settings
            .downloads_root
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_downloads_dir.clone())
    }

    /// File tải về không được nằm trong source của dự án.
    pub fn ensure_download_root_outside_source(
        &self,
        inner: &crate::state::Inner,
        source_root: &Path,
    ) -> AppResult<()> {
        let root = self.effective_download_root(inner);
        let root_canon = if root.exists() {
            dunce::canonicalize(&root).unwrap_or(root)
        } else {
            root
        };
        let src_canon = dunce::canonicalize(source_root).unwrap_or_else(|_| source_root.to_path_buf());
        if root_canon.starts_with(&src_canon) {
            return Err(format!(
                "Thư mục tải xuống ({}) đang nằm trong source của dự án ({}). Hãy đổi thư mục tải xuống trong Cài đặt hoặc chọn source khác.",
                root_canon.display(),
                src_canon.display()
            ));
        }
        Ok(())
    }

    pub fn view_for(&self, inner: &crate::state::Inner, file: &ProjectFile) -> AppResult<ProjectView> {
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == file.id)
            .ok_or_else(|| "Dự án không còn trong thư viện.".to_string())?;
        Ok(make_project_view(
            &inner.library,
            file.clone(),
            Path::new(&entry.file_path),
        ))
    }

    pub fn create_project(
        &self,
        name: &str,
        parent_dir: &str,
        profile_id: Option<&str>,
    ) -> AppResult<ProjectView> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Tên dự án không được để trống.".into());
        }
        if name.chars().count() > 100 {
            return Err("Tên dự án quá dài (tối đa 100 ký tự).".into());
        }
        let parent = PathBuf::from(parent_dir);
        if !parent.is_dir() {
            return Err("Thư mục cha không tồn tại hoặc không phải thư mục.".into());
        }
        let parent = dunce::canonicalize(&parent)
            .map_err(|e| format!("Không truy cập được thư mục cha: {}", e))?;
        let folder = folder_name_from_project(name);
        let source_root = parent.join(&folder);
        let mut created_dir = false;
        if source_root.exists() {
            if !source_root.is_dir() {
                return Err(format!("{} đã tồn tại và không phải thư mục.", source_root.display()));
            }
            let non_empty = std::fs::read_dir(&source_root)
                .map_err(|e| format!("Không đọc được thư mục {}: {}", source_root.display(), e))?
                .next()
                .is_some();
            if non_empty {
                return Err(format!(
                    "Thư mục {} đã tồn tại và không trống. Hãy chọn tên khác hoặc dùng chế độ 'Dùng thư mục có sẵn'.",
                    source_root.display()
                ));
            }
        } else {
            ensure_dir(&source_root)?;
            created_dir = true;
        }

        let code_dir = source_root.join(crate::layout::SOURCE_DIR);
        ensure_dir(&code_dir)?;
        let result = self.finish_new_project(name, &source_root, profile_id, crate::layout::SOURCE_DIR);
        if result.is_err() {
            let _ = std::fs::remove_dir(&code_dir);
            if created_dir {
                let _ = std::fs::remove_dir(&source_root);
            }
        }
        result
    }

    pub fn adopt_project(
        &self,
        name: &str,
        folder_path: &str,
        profile_id: Option<&str>,
    ) -> AppResult<ProjectView> {
        let folder = PathBuf::from(folder_path);
        if !folder.is_dir() {
            return Err("Thư mục dự án không tồn tại hoặc không phải thư mục.".into());
        }
        let folder = dunce::canonicalize(&folder)
            .map_err(|e| format!("Không truy cập được thư mục dự án: {}", e))?;
        let project_file = folder.join(PROJECT_FILE_NAME);
        if project_file.exists() {
            return Err(format!(
                "Thư mục này đã có {}. Hãy dùng 'Mở từ file project'.",
                PROJECT_FILE_NAME
            ));
        }
        let default_name = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Dự án".to_string());
        let name = if name.trim().is_empty() { default_name.as_str() } else { name.trim() };
        if name.chars().count() > 100 {
            return Err("Tên dự án quá dài (tối đa 100 ký tự).".into());
        }
        self.finish_new_project(name, &folder, profile_id, ".")
    }

    fn finish_new_project(
        &self,
        name: &str,
        source_root: &Path,
        profile_id: Option<&str>,
        source_rel: &str,
    ) -> AppResult<ProjectView> {
        let source_canon = dunce::canonicalize(source_root)
            .map_err(|e| format!("Không truy cập được thư mục dự án: {}", e))?;
        let mut inner = self.lock_inner()?;
        self.ensure_download_root_outside_source(&inner, &source_canon.join(source_rel))?;

        let project_id = new_id();
        let now = now_iso();
        let mut file = new_project_file(project_id.clone(), name.to_string(), now);
        let chosen_profile = match profile_id {
            Some(id) if !id.is_empty() => inner
                .profiles
                .iter()
                .find(|p| p.id == id)
                .cloned()
                .ok_or_else(|| "Profile trình duyệt đã chọn không tồn tại.".to_string())?,
            _ => inner
                .profiles
                .first()
                .cloned()
                .ok_or_else(|| "Chưa có profile trình duyệt nào.".to_string())?,
        };
        file.source_root = source_rel.to_string();
        file.profiles.push(ProjectProfileRef {
            id: chosen_profile.id.clone(),
            name: chosen_profile.name.clone(),
            chat_url: None,
        });

        let project_file_path = source_canon.join(PROJECT_FILE_NAME);
        if project_file_path.exists() {
            return Err(format!(
                "{} đã tồn tại trong thư mục dự án.",
                PROJECT_FILE_NAME
            ));
        }
        write_project_file(&project_file_path, &file)?;
        if let Err(e) = ensure_project_file_excluded(&source_canon, PROJECT_FILE_NAME) {
            let _ = std::fs::remove_file(&project_file_path);
            return Err(e);
        }

        inner.library.entries.push(LibraryEntry {
            id: project_id.clone(),
            file_path: path_string(&project_file_path),
        });
        inner
            .library
            .active_profile_by_project
            .insert(project_id.clone(), chosen_profile.id.clone());
        inner.library.active_project_id = Some(project_id.clone());
        if let Err(e) = inner.save_library(&self.app_data_dir) {
            inner.library.entries.retain(|entry| entry.id != project_id);
            let _ = std::fs::remove_file(&project_file_path);
            return Err(e);
        }
        Ok(make_project_view(&inner.library, file, &project_file_path))
    }

    pub fn open_project_file(&self, file_path: &str) -> AppResult<ProjectView> {
        let path = PathBuf::from(file_path);
        let path = dunce::canonicalize(&path)
            .map_err(|e| format!("Không tìm thấy file project {}: {}", path.display(), e))?;
        if !path.is_file() {
            return Err("Đường dẫn đã chọn không phải file project.".into());
        }
        let mut file = read_project_file(&path)?;
        let root = project_root_from_file(&path)?;

        let mut inner = self.lock_inner()?;
        self.ensure_download_root_outside_source(&inner, &root)?;

        // Đồng bộ profile trong file với registry cục bộ. Profile mới (máy khác mang sang)
        // chỉ là "vỏ" rỗng: dữ liệu đăng nhập/cookie không bao giờ nằm trong file project.
        let mut file_dirty = false;
        let mut new_profiles: Vec<Profile> = Vec::new();
        for pref in file.profiles.iter_mut() {
            match inner.profiles.iter().find(|p| p.id == pref.id) {
                Some(local) => {
                    if pref.name != local.name {
                        pref.name = local.name.clone();
                        file_dirty = true;
                    }
                    let data_dir = PathBuf::from(&local.data_dir);
                    if !data_dir.is_dir() {
                        ensure_dir(&data_dir)?;
                    }
                }
                None => {
                    let data_dir = self.app_data_dir.join("webview-profiles").join(&pref.id);
                    let profile = Profile {
                        id: pref.id.clone(),
                        name: pref.name.clone(),
                        data_dir: path_string(&data_dir),
                        created_at: now_iso(),
                    };
                    ensure_dir(&data_dir)?;
                    new_profiles.push(profile);
                }
            }
        }
        let profiles_dirty = !new_profiles.is_empty();
        inner.profiles.extend(new_profiles);

        // Cập nhật thư viện: nếu id đã có thì trỏ sang file mới chọn.
        let path_str = path_string(&path);
        match inner.library.entries.iter_mut().find(|entry| entry.id == file.id) {
            Some(entry) => entry.file_path = path_str,
            None => inner.library.entries.push(LibraryEntry {
                id: file.id.clone(),
                file_path: path_str,
            }),
        }
        let active_profile = active_profile_for(&inner.library, &file);
        if let Some(active) = &active_profile {
            inner
                .library
                .active_profile_by_project
                .insert(file.id.clone(), active.clone());
        }
        inner.library.active_project_id = Some(file.id.clone());

        if profiles_dirty {
            inner.save_profiles(&self.app_data_dir)?;
        }
        inner.save_library(&self.app_data_dir)?;
        if file_dirty {
            file.updated_at = now_iso();
            write_project_file(&path, &file)?;
        }
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == file.id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dự án vừa mở.".to_string())?;
        Ok(make_project_view(&inner.library, file, Path::new(&entry.file_path)))
    }

    pub fn rename_project(&self, project_id: &str, new_name: &str) -> AppResult<ProjectView> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return Err("Tên dự án không được để trống.".into());
        }
        if new_name.chars().count() > 100 {
            return Err("Tên dự án quá dài (tối đa 100 ký tự).".into());
        }
        let inner = self.lock_inner()?;
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dự án.".to_string())?;
        let path = PathBuf::from(&entry.file_path);
        let mut file = read_project_file(&path)?;
        file.name = new_name.to_string();
        file.updated_at = now_iso();
        write_project_file(&path, &file)?;
        Ok(make_project_view(&inner.library, file, &path))
    }

    pub fn set_project_pinned(&self, project_id: &str, pinned: bool) -> AppResult<ProjectView> {
        let inner = self.lock_inner()?;
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dự án.".to_string())?;
        let path = PathBuf::from(&entry.file_path);
        let mut file = read_project_file(&path)?;
        file.pinned = pinned;
        file.updated_at = now_iso();
        write_project_file(&path, &file)?;
        Ok(make_project_view(&inner.library, file, &path))
    }

    pub fn set_active_project(&self, project_id: &str) -> AppResult<()> {
        let mut inner = self.lock_inner()?;
        if !inner.library.entries.iter().any(|entry| entry.id == project_id) {
            return Err("Không tìm thấy dự án.".into());
        }
        inner.library.active_project_id = Some(project_id.to_string());
        inner.save_library(&self.app_data_dir)
    }

    pub fn set_project_active_profile(
        &self,
        project_id: &str,
        profile_id: &str,
    ) -> AppResult<ProjectView> {
        let mut inner = self.lock_inner()?;
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dự án.".to_string())?;
        let path = PathBuf::from(&entry.file_path);
        let file = read_project_file(&path)?;
        if !file.profiles.iter().any(|p| p.id == profile_id) {
            return Err("Profile này chưa được liên kết với dự án.".into());
        }
        inner
            .library
            .active_profile_by_project
            .insert(project_id.to_string(), profile_id.to_string());
        inner.save_library(&self.app_data_dir)?;
        Ok(make_project_view(&inner.library, file, &path))
    }

    pub fn link_project_profile(&self, project_id: &str, profile_id: &str) -> AppResult<ProjectView> {
        let mut inner = self.lock_inner()?;
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dự án.".to_string())?;
        let profile = inner
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy profile trình duyệt.".to_string())?;
        let path = PathBuf::from(&entry.file_path);
        let mut file = read_project_file(&path)?;
        if !file.profiles.iter().any(|p| p.id == profile_id) {
            file.profiles.push(ProjectProfileRef {
                id: profile.id.clone(),
                name: profile.name.clone(),
                chat_url: None,
            });
            file.updated_at = now_iso();
            write_project_file(&path, &file)?;
        }
        if !inner
            .library
            .active_profile_by_project
            .contains_key(project_id)
        {
            inner
                .library
                .active_profile_by_project
                .insert(project_id.to_string(), profile_id.to_string());
            inner.save_library(&self.app_data_dir)?;
        }
        Ok(make_project_view(&inner.library, file, &path))
    }

    pub fn unlink_project_profile(&self, project_id: &str, profile_id: &str) -> AppResult<ProjectView> {
        let mut inner = self.lock_inner()?;
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dự án.".to_string())?;
        let path = PathBuf::from(&entry.file_path);
        let mut file = read_project_file(&path)?;
        let before = file.profiles.len();
        file.profiles.retain(|p| p.id != profile_id);
        if file.profiles.len() != before {
            file.updated_at = now_iso();
            write_project_file(&path, &file)?;
        }
        if inner
            .library
            .active_profile_by_project
            .get(project_id)
            .map(|id| id == profile_id)
            .unwrap_or(false)
        {
            inner.library.active_profile_by_project.remove(project_id);
            inner.save_library(&self.app_data_dir)?;
        }
        Ok(make_project_view(&inner.library, file, &path))
    }

    /// Lưu chat URL cho cặp project/profile. Trả về URL đã lưu.
    /// Lưu chat gốc chỉ khi chưa có; trả về link đang được lưu.
    pub fn remember_chat_url(
        &self,
        project_id: &str,
        profile_id: &str,
        url: &str,
    ) -> AppResult<ProjectProfileRef> {
        let path = {
            let inner = self.lock_inner()?;
            inner
                .library
                .entries
                .iter()
                .find(|entry| entry.id == project_id)
                .map(|entry| PathBuf::from(&entry.file_path))
                .ok_or_else(|| "Không tìm thấy dự án.".to_string())?
        };
        let existing = read_project_file(&path)?
            .profiles
            .into_iter()
            .find(|p| p.id == profile_id && p.chat_url.is_some());
        match existing {
            Some(pref) => Ok(pref),
            None => self.set_chat_url(project_id, profile_id, url),
        }
    }

    pub fn set_chat_url(
        &self,
        project_id: &str,
        profile_id: &str,
        url: &str,
    ) -> AppResult<ProjectProfileRef> {
        let inner = self.lock_inner()?;
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dự án.".to_string())?;
        let path = PathBuf::from(&entry.file_path);
        let mut file = read_project_file(&path)?;
        let pref = file
            .profiles
            .iter_mut()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| "Profile này chưa được liên kết với dự án.".to_string())?;
        if pref.chat_url.as_deref() != Some(url) {
            pref.chat_url = Some(url.to_string());
            let updated = pref.clone();
            file.updated_at = now_iso();
            write_project_file(&path, &file)?;
            return Ok(updated);
        }
        Ok(pref.clone())
    }

    pub fn remove_project(
        &self,
        project_id: &str,
        delete_source: bool,
        confirm_name: Option<&str>,
    ) -> AppResult<()> {
        let mut inner = self.lock_inner()?;
        let entry = inner
            .library
            .entries
            .iter()
            .find(|entry| entry.id == project_id)
            .cloned()
            .ok_or_else(|| "Không tìm thấy dự án.".to_string())?;
        let path = PathBuf::from(&entry.file_path);
        let file = read_project_file(&path)?;
        let root = project_root_from_file(&path)?;

        if delete_source {
            let typed = confirm_name.unwrap_or("").trim();
            if typed != file.name {
                return Err(format!(
                    "CONFIRM_REQUIRED: Hãy nhập đúng tên dự án '{}' để xác nhận xóa source.",
                    file.name
                ));
            }
            ensure_safe_to_delete(&root, &self.app_data_dir)?;
            // Chuyển source vào Thùng rác Windows thay vì xóa vĩnh viễn.
            trash::delete(&root).map_err(|e| {
                format!(
                    "Không chuyển được source vào Thùng rác (có thể file đang mở trong chương trình khác): {}",
                    e
                )
            })?;
        }

        // Cấu trúc mới: source đã vào Thùng rác thì bỏ luôn file dự án, thư mục rỗng mới bị xóa.
        if delete_source && file.source_root == crate::layout::SOURCE_DIR {
            let _ = std::fs::remove_file(&path);
            if let Some(container) = path.parent() {
                let _ = std::fs::remove_dir(container);
            }
        }

        inner.library.entries.retain(|entry| entry.id != project_id);
        inner.library.active_profile_by_project.remove(project_id);
        if inner.library.active_project_id.as_deref() == Some(project_id) {
            inner.library.active_project_id = inner.library.entries.first().map(|entry| entry.id.clone());
        }
        inner.save_library(&self.app_data_dir)?;
        inner.baselines.remove(project_id);
        let _ = inner.save_baselines(&self.app_data_dir);
        Ok(())
    }
}

/// Chặn xóa nhầm các thư mục hệ thống quan trọng.
pub fn ensure_safe_to_delete(root: &Path, app_data_dir: &Path) -> AppResult<()> {
    let root_canon = dunce::canonicalize(root)
        .map_err(|e| format!("Không truy cập được thư mục source: {}", e))?;
    if root_canon.parent().is_none() {
        return Err("Từ chối xóa ổ đĩa hoặc thư mục gốc.".into());
    }
    // Thư mục chưa tồn tại: chuẩn hóa phần cha đã có (tránh lệch tên ngắn 8.3 như RUNNER~1).
    let data_canon = app_data_dir
        .ancestors()
        .find_map(|parent| {
            let canon = dunce::canonicalize(parent).ok()?;
            let rest = app_data_dir.strip_prefix(parent).ok()?;
            Some(canon.join(rest))
        })
        .unwrap_or_else(|| app_data_dir.to_path_buf());
    if root_canon == data_canon || data_canon.starts_with(&root_canon) {
        return Err("Từ chối xóa: thư mục source chứa dữ liệu ứng dụng hoặc là thư mục người dùng.".into());
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        if let Ok(home_canon) = dunce::canonicalize(PathBuf::from(home)) {
            if root_canon == home_canon || home_canon.starts_with(&root_canon) {
                return Err("Từ chối xóa thư mục người dùng hoặc thư mục cha của nó.".into());
            }
        }
    }
    if root_canon.file_name().is_none() {
        return Err("Từ chối xóa thư mục gốc.".into());
    }
    if is_project_file_name(
        root_canon
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
            .as_str(),
    ) {
        return Err("Từ chối xóa: đường dẫn không hợp lệ.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::normalize_relative;
    use crate::state::DownloadStatus;

    fn setup_state() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load(dir.path()).unwrap();
        (dir, state)
    }

    #[test]
    fn default_profile_is_seeded_with_own_data_dir() {
        let (_dir, state) = setup_state();
        let boot = state.bootstrap().unwrap();
        assert_eq!(boot.profiles.len(), 1);
        let profile = &boot.profiles[0];
        assert_eq!(profile.name, "Cá nhân");
        assert!(Path::new(&profile.data_dir).is_dir());
        assert!(Path::new(&profile.data_dir).starts_with(&state.app_data_dir));
    }

    #[test]
    fn create_project_writes_portable_json_with_relative_root() {
        let (dir, state) = setup_state();
        let parent = dir.path().join("projects");
        std::fs::create_dir_all(&parent).unwrap();
        let profile_id = state.bootstrap().unwrap().profiles[0].id.clone();
        let view = state
            .create_project("Ứng dụng mẫu", &path_string(&parent), Some(&profile_id))
            .unwrap();
        let file_path = Path::new(&view.file_path);
        assert!(file_path.is_file());
        assert_eq!(file_path.file_name().unwrap().to_string_lossy(), PROJECT_FILE_NAME);
        assert!(Path::new(&view.source_path).ends_with(Path::new("Ứng-dụng-mẫu").join("source")));
        assert_eq!(view.active_profile_id.as_deref(), Some(profile_id.as_str()));
        assert_eq!(view.profiles.len(), 1);
        let text = std::fs::read_to_string(file_path).unwrap();
        assert!(text.contains("\"source_root\": \"source\""));
        assert!(!text.contains("token"));
        assert!(!text.contains("cookie"));
        let parsed: ProjectFile = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.id, view.id);
        assert_eq!(parsed.profiles[0].chat_url, None);
    }

    #[test]
    fn creating_two_projects_with_same_name_is_rejected_when_folder_not_empty() {
        let (dir, state) = setup_state();
        let parent = dir.path().join("projects");
        std::fs::create_dir_all(&parent).unwrap();
        let p = path_string(&parent);
        state.create_project("Demo", &p, None).unwrap();
        assert!(state.create_project("Demo", &p, None).is_err());
    }

    #[test]
    fn open_project_file_imports_missing_profile_as_empty_local_profile() {
        let (dir, state) = setup_state();
        let parent = dir.path().join("projects");
        std::fs::create_dir_all(&parent).unwrap();
        let view = state
            .create_project("Demo", &path_string(&parent), None)
            .unwrap();
        // Giả lập file mang từ máy khác: id profile lạ, chưa có trong registry máy này.
        let mut file = read_project_file(Path::new(&view.file_path)).unwrap();
        file.id = "project-from-other-machine".into();
        file.profiles = vec![ProjectProfileRef {
            id: "foreign-profile-id".into(),
            name: "Công việc".into(),
            chat_url: Some("https://claude.ai/chat/abc".into()),
        }];
        let incoming = dir.path().join("incoming");
        // Mang dự án sang máy khác thì thư mục source đi cùng file dự án.
        std::fs::create_dir_all(incoming.join(&file.source_root)).unwrap();
        let foreign_path = incoming.join("foreign.claude-project.json");
        write_project_file(&foreign_path, &file).unwrap();

        let opened = state.open_project_file(&path_string(&foreign_path)).unwrap();
        assert_eq!(opened.id, "project-from-other-machine");
        assert_eq!(opened.profiles[0].name, "Công việc");
        assert_eq!(
            opened.profiles[0].chat_url.as_deref(),
            Some("https://claude.ai/chat/abc")
        );
        let boot = state.bootstrap().unwrap();
        assert!(boot.profiles.iter().any(|p| p.id == "foreign-profile-id"));
        let imported = boot.profiles.iter().find(|p| p.id == "foreign-profile-id").unwrap();
        assert!(Path::new(&imported.data_dir).is_dir());
        let raw = std::fs::read_to_string(&foreign_path).unwrap();
        assert!(!raw.contains("cookie"));
    }

    #[test]
    fn link_multiple_profiles_and_switch_active() {
        let (_dir, state) = setup_state();
        let parent = tempfile::tempdir().unwrap();
        let view = state
            .create_project("Demo", &path_string(parent.path()), None)
            .unwrap();
        let second = state.create_profile("Công việc").unwrap();
        let linked = state.link_project_profile(&view.id, &second.id).unwrap();
        assert_eq!(linked.profiles.len(), 2);
        let switched = state.set_project_active_profile(&view.id, &second.id).unwrap();
        assert_eq!(switched.active_profile_id.as_deref(), Some(second.id.as_str()));
        let unlinked = state.unlink_project_profile(&view.id, &second.id).unwrap();
        assert_eq!(unlinked.profiles.len(), 1);
        assert_eq!(
            unlinked.active_profile_id.as_deref(),
            Some(view.profiles[0].id.as_str())
        );
    }

    #[test]
    fn chat_url_is_stored_per_project_profile() {
        let (_dir, state) = setup_state();
        let parent = tempfile::tempdir().unwrap();
        let view = state
            .create_project("Chat", &path_string(parent.path()), None)
            .unwrap();
        let profile_id = view.profiles[0].id.clone();
        state
            .set_chat_url(&view.id, &profile_id, "https://claude.ai/chat/123")
            .unwrap();
        let file = read_project_file(Path::new(&view.file_path)).unwrap();
        assert_eq!(
            file.profiles[0].chat_url.as_deref(),
            Some("https://claude.ai/chat/123")
        );
    }

    #[test]
    fn remembered_chat_url_is_not_overwritten() {
        let (_dir, state) = setup_state();
        let parent = tempfile::tempdir().unwrap();
        let view = state
            .create_project("Lock", &path_string(parent.path()), None)
            .unwrap();
        let profile_id = view.profiles[0].id.clone();
        state.remember_chat_url(&view.id, &profile_id, "https://claude.ai/chat/first").unwrap();
        let kept = state
            .remember_chat_url(&view.id, &profile_id, "https://claude.ai/chat/second")
            .unwrap();
        assert_eq!(kept.chat_url.as_deref(), Some("https://claude.ai/chat/first"));
    }

    #[test]
    fn rename_pin_and_remove_without_deleting_source() {
        let (_dir, state) = setup_state();
        let parent = tempfile::tempdir().unwrap();
        let view = state
            .create_project("Old", &path_string(parent.path()), None)
            .unwrap();
        let renamed = state.rename_project(&view.id, "New name").unwrap();
        assert_eq!(renamed.name, "New name");
        let pinned = state.set_project_pinned(&view.id, true).unwrap();
        assert!(pinned.pinned);
        state.remove_project(&view.id, false, None).unwrap();
        assert!(Path::new(&view.source_path).is_dir());
        assert!(state.bootstrap().unwrap().projects.is_empty());
    }

    #[test]
    fn delete_source_requires_exact_name_confirmation() {
        let (_dir, state) = setup_state();
        let parent = tempfile::tempdir().unwrap();
        let view = state
            .create_project("Xóa tôi", &path_string(parent.path()), None)
            .unwrap();
        let err = state.remove_project(&view.id, true, Some("sai tên")).unwrap_err();
        assert!(err.starts_with("CONFIRM_REQUIRED"));
        assert!(Path::new(&view.source_path).is_dir());
        // Không gọi trash::delete trong unit test để tránh phụ thuộc desktop; kiểm tra bước xác nhận.
    }

    #[test]
    fn custom_downloads_root_inside_source_is_rejected() {
        let (dir, state) = setup_state();
        let parent = dir.path().join("projects");
        std::fs::create_dir_all(&parent).unwrap();
        let src = parent.join("Demo");
        std::fs::create_dir_all(&src).unwrap();
        let inside = src.join("downloads");
        std::fs::create_dir_all(&inside).unwrap();
        {
            let mut inner = state.lock_inner().unwrap();
            inner.settings.downloads_root = Some(path_string(&inside));
        }
        let err = state
            .adopt_project("Demo", &path_string(&src), None)
            .unwrap_err();
        assert!(err.contains("Thư mục tải xuống"));
        assert!(!src.join(PROJECT_FILE_NAME).exists());
    }

    #[test]
    fn ensure_safe_to_delete_blocks_root_and_app_data_parents() {
        let (dir, state) = setup_state();
        // thư mục cha của app data: phải bị chặn
        assert!(ensure_safe_to_delete(dir.path(), &state.app_data_dir.join("x")).is_err());
        let normal = dir.path().join("project");
        std::fs::create_dir_all(&normal).unwrap();
        assert!(ensure_safe_to_delete(&normal, &state.app_data_dir).is_ok());
    }

    #[test]
    fn project_file_json_never_contains_auth_material() {
        let (_dir, state) = setup_state();
        let parent = tempfile::tempdir().unwrap();
        let view = state
            .create_project("Safe", &path_string(parent.path()), None)
            .unwrap();
        let raw = std::fs::read_to_string(&view.file_path).unwrap();
        for forbidden in ["token", "cookie", "session", "password", "ghp_", "github_pat_"] {
            assert!(!raw.to_lowercase().contains(forbidden), "không được chứa {forbidden}");
        }
        // downloads snapshot fields vẫn hợp lệ
        let _ = normalize_relative("a/b");
        let _ = DownloadStatus::Completed;
    }
}
