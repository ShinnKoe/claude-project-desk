//! Cấu trúc dự án: <dự án>/{.claude-project.json, source/, build/, release/}.
//! Dấu nhận biết là `source_root = "source"` trong file dự án, không dựa vào tên thư mục.

use crate::paths::PROJECT_FILE_NAME;
use crate::project::ensure_safe_to_delete;
use crate::state::{read_project_file, write_project_file, AppState};
use crate::util::AppResult;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const SOURCE_DIR: &str = "source";
const MOVING_DIR: &str = ".cpd-moving";

#[derive(Clone, Debug, Serialize)]
pub struct LayoutPending {
    pub id: String,
    pub name: String,
    pub path: String,
    /// Thư mục chỉ có source/ (build/, release/): có thể đã đúng cấu trúc, cần người dùng chọn.
    pub ambiguous: bool,
}

fn entries(dir: &Path) -> AppResult<Vec<PathBuf>> {
    std::fs::read_dir(dir)
        .and_then(|list| list.map(|e| e.map(|e| e.path())).collect())
        .map_err(|e| format!("Không đọc được thư mục {}: {}", dir.display(), e))
}

fn looks_already_split(root: &Path) -> bool {
    root.join(SOURCE_DIR).is_dir()
        && entries(root)
            .map(|list| {
                list.iter().all(|p| {
                    p.file_name()
                        .map(|n| [PROJECT_FILE_NAME, SOURCE_DIR, "build", "release"].iter().any(|k| n == *k))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false)
}

/// Đổi tên từng mục từ `from` sang `to`; lỗi giữa chừng thì trả lại hết như cũ.
fn move_all(from: &Path, to: &Path, skip: &[&str]) -> AppResult<()> {
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    for path in entries(from)? {
        let Some(name) = path.file_name() else { continue };
        if skip.iter().any(|s| name == *s) {
            continue;
        }
        let target = to.join(name);
        let result = if target.exists() {
            Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "đích đã tồn tại"))
        } else {
            std::fs::rename(&path, &target)
        };
        if let Err(e) = result {
            for (old, new) in done.into_iter().rev() {
                let _ = std::fs::rename(new, old);
            }
            return Err(format!(
                "Không chuyển được {} (đang mở trong chương trình khác?): {}",
                path.display(),
                e
            ));
        }
        done.push((path, target));
    }
    Ok(())
}

/// Hoàn tất hoặc hoàn tác lần chuyển bị ngắt giữa chừng (mất điện, app bị tắt).
pub fn recover(project_file: &Path) {
    let Some(root) = project_file.parent() else { return };
    let moving = root.join(MOVING_DIR);
    if !moving.is_dir() {
        return;
    }
    let Ok(file) = read_project_file(project_file) else { return };
    if file.source_root == SOURCE_DIR {
        if !root.join(SOURCE_DIR).exists() {
            let _ = std::fs::rename(&moving, root.join(SOURCE_DIR));
        }
    } else if move_all(&moving, root, &[]).is_ok() {
        let _ = std::fs::remove_dir(&moving);
    }
}

fn split_folder(project_file: &Path) -> AppResult<()> {
    let root = project_file.parent().ok_or("File dự án không có thư mục cha.")?;
    let mut file = read_project_file(project_file)?;
    let moving = root.join(MOVING_DIR);
    std::fs::create_dir(&moving).map_err(|e| format!("Không tạo được thư mục tạm: {}", e))?;
    if let Err(e) = move_all(root, &moving, &[PROJECT_FILE_NAME, MOVING_DIR]) {
        let _ = std::fs::remove_dir(&moving);
        return Err(e);
    }
    let undo = |message: String| {
        if move_all(&moving, root, &[]).is_ok() {
            let _ = std::fs::remove_dir(&moving);
        }
        Err(message)
    };
    file.source_root = SOURCE_DIR.to_string();
    if let Err(e) = write_project_file(project_file, &file) {
        return undo(e);
    }
    if let Err(e) = std::fs::rename(&moving, root.join(SOURCE_DIR)) {
        file.source_root = ".".to_string();
        let _ = write_project_file(project_file, &file);
        return undo(format!("Không tạo được thư mục source: {}", e));
    }
    Ok(())
}

impl AppState {
    fn project_files(&self) -> AppResult<Vec<(String, PathBuf)>> {
        Ok(self
            .lock_inner()?
            .library
            .entries
            .iter()
            .map(|e| (e.id.clone(), PathBuf::from(&e.file_path)))
            .collect())
    }

    /// Các dự án còn theo cấu trúc cũ.
    pub fn layout_pending(&self) -> AppResult<Vec<LayoutPending>> {
        let mut pending = Vec::new();
        for (id, path) in self.project_files()? {
            let (Ok(file), Some(root)) = (read_project_file(&path), path.parent()) else { continue };
            if file.source_root == "." {
                pending.push(LayoutPending {
                    id,
                    name: file.name,
                    path: root.display().to_string(),
                    ambiguous: looks_already_split(root),
                });
            }
        }
        Ok(pending)
    }

    /// `move_files = false` chỉ dùng khi thư mục đã đúng cấu trúc: đánh dấu, không di chuyển gì.
    pub fn layout_migrate(&self, project_id: &str, move_files: bool) -> AppResult<()> {
        let _apply = self.apply_op.lock().map_err(|_| "Đang có thao tác ghi file khác.".to_string())?;
        let all = self.project_files()?;
        let path = all
            .iter()
            .find(|(id, _)| id == project_id)
            .map(|(_, p)| p.clone())
            .ok_or("Không tìm thấy dự án.")?;
        let root = path.parent().ok_or("File dự án không có thư mục cha.")?;
        recover(&path);
        let mut file = read_project_file(&path)?;
        if file.source_root != "." {
            return Ok(());
        }
        if !move_files {
            if !looks_already_split(root) {
                return Err("Thư mục này chưa đúng cấu trúc nên không thể chỉ đánh dấu.".into());
            }
            file.source_root = SOURCE_DIR.to_string();
            return write_project_file(&path, &file);
        }
        // Không di chuyển ổ đĩa, thư mục người dùng hay thư mục chứa dự án khác.
        ensure_safe_to_delete(root, &self.app_data_dir)
            .map_err(|_| "Thư mục này quá rộng (ổ đĩa/thư mục người dùng) nên app không di chuyển.".to_string())?;
        if all.iter().any(|(id, p)| id != project_id && p.starts_with(root)) {
            return Err("Bên trong có dự án khác của app, hãy tách ra trước.".into());
        }
        self.stop_project_terminal(project_id);
        split_folder(&path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::path_string;

    fn legacy() -> (tempfile::TempDir, AppState, String, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load(&dir.path().join("appdata")).unwrap();
        let folder = dir.path().join("old");
        std::fs::create_dir_all(folder.join("source")).unwrap();
        std::fs::write(folder.join("source").join("main.rs"), "x").unwrap();
        std::fs::write(folder.join("a.txt"), "a").unwrap();
        let id = state.adopt_project("Old", &path_string(&folder), None).unwrap().id;
        (dir, state, id, folder)
    }

    #[test]
    fn migrate_keeps_an_existing_source_folder_inside_source() {
        let (_dir, state, id, folder) = legacy();
        assert!(!state.layout_pending().unwrap()[0].ambiguous);
        state.layout_migrate(&id, true).unwrap();
        assert!(folder.join("source").join("source").join("main.rs").is_file());
        assert!(folder.join("source").join("a.txt").is_file());
        assert!(folder.join(PROJECT_FILE_NAME).is_file());
        assert!(state.layout_pending().unwrap().is_empty());
        assert!(state.project_context(&id).unwrap().root.ends_with("source"));
    }

    #[test]
    fn interrupted_move_is_rolled_back() {
        let (_dir, _state, _id, folder) = legacy();
        let moving = folder.join(MOVING_DIR);
        std::fs::create_dir(&moving).unwrap();
        std::fs::rename(folder.join("a.txt"), moving.join("a.txt")).unwrap();
        recover(&folder.join(PROJECT_FILE_NAME));
        assert!(folder.join("a.txt").is_file());
        assert!(!moving.exists());
    }
}
