//! Gom sản phẩm từ build/ sang release/<thời gian>/ và thao tác trên đó.
use crate::state::AppState;
use crate::util::{now_compact, AppResult};
use serde::Serialize;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Serialize)]
pub struct ReleaseFile {
    pub path: String,
    pub size: u64,
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(t) if t.is_dir() => files_under(&entry.path(), out),
            Ok(t) if t.is_file() => out.push(entry.path()),
            _ => {}
        }
    }
}

/// Ưu tiên release/, rồi dist/, rồi bộ cài của Tauri. Các thư mục này được xóa trước mỗi build.
pub fn collect(build: &Path, container: &Path) -> AppResult<usize> {
    for candidate in ["release", "dist", "src-tauri/target/release/bundle", "target/release/bundle"] {
        let from = build.join(candidate);
        let mut files = Vec::new();
        files_under(&from, &mut files);
        if files.is_empty() {
            continue;
        }
        let to = container.join("release").join(now_compact());
        for file in &files {
            let target = to.join(file.strip_prefix(&from).map_err(|e| e.to_string())?);
            std::fs::create_dir_all(target.parent().ok_or("Đường dẫn lỗi.")?).map_err(|e| e.to_string())?;
            std::fs::copy(file, &target).map_err(|e| format!("Không chép được sản phẩm: {}", e))?;
        }
        return Ok(files.len());
    }
    Ok(0)
}

impl AppState {
    fn release_root(&self, project_id: &str) -> AppResult<PathBuf> {
        let ctx = self.project_context(project_id)?;
        Ok(ctx.file_path.parent().ok_or("Thiếu thư mục dự án.")?.join("release"))
    }

    pub fn release_list(&self, project_id: &str) -> AppResult<Vec<ReleaseFile>> {
        let root = self.release_root(project_id)?;
        let mut files = Vec::new();
        files_under(&root, &mut files);
        let mut list: Vec<ReleaseFile> = files
            .iter()
            .filter_map(|f| {
                Some(ReleaseFile {
                    path: f.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/"),
                    size: f.metadata().ok()?.len(),
                })
            })
            .collect();
        list.sort_by(|a, b| b.path.cmp(&a.path));
        Ok(list)
    }

    /// action: open | reveal | delete. Xóa vào Thùng rác; thư mục hết file thì bỏ luôn.
    pub fn release_action(&self, project_id: &str, path: &str, action: &str) -> AppResult<()> {
        if !Path::new(path).components().all(|c| matches!(c, Component::Normal(_))) {
            return Err("Đường dẫn không hợp lệ.".into());
        }
        let root = self.release_root(project_id)?;
        let target = path.split('/').fold(root.clone(), |p, part| p.join(part));
        if !target.exists() {
            return Err("File không còn tồn tại.".into());
        }
        match action {
            "open" => Command::new("explorer").arg(&target).spawn().map(|_| ()).map_err(|e| e.to_string()),
            "reveal" => Command::new("explorer")
                .arg("/select,")
                .arg(&target)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "delete" => {
                trash::delete(&target).map_err(|e| format!("Không xóa được: {}", e))?;
                let mut dir = target.parent();
                while let Some(d) = dir.filter(|d| *d != root) {
                    if std::fs::remove_dir(d).is_err() {
                        break;
                    }
                    dir = d.parent();
                }
                Ok(())
            }
            _ => Err("Thao tác không hỗ trợ.".into()),
        }
    }
}
