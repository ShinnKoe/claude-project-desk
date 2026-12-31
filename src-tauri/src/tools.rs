//! Copy source thành zip, thao tác trên file trong cây mã nguồn, build sạch.
use crate::paths::unique_file_path;
use crate::state::AppState;
use crate::util::{now_compact, AppResult};
use std::path::{Component, Path};
use std::process::Command;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;

/// Đặt file vào clipboard để dán (Ctrl+V) như khi Copy trong Explorer.
fn clipboard_file(path: &Path) -> AppResult<()> {
    let mut command = Command::new("powershell");
    // Đường dẫn đi qua biến môi trường để tên file không bị hiểu thành lệnh.
    command
        .args(["-NoProfile", "-Command", "Set-Clipboard -LiteralPath $env:CPD_CLIP -ErrorAction Stop"])
        .env("CPD_CLIP", path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        _ => Err(format!("Không chép được vào clipboard. File ở: {}", path.display())),
    }
}

/// Không đưa vào zip: Git, cache/đầu ra build và file bí mật.
fn skipped(name: &str, is_dir: bool) -> bool {
    if is_dir {
        matches!(name, ".git" | "node_modules" | "target" | ".venv" | "__pycache__" | ".gradle")
    } else {
        name == ".env" || (name.starts_with(".env.") && !name.ends_with(".example"))
    }
}

fn zip_folder(root: &Path, out: &Path) -> AppResult<usize> {
    let fail = |e: &dyn std::fmt::Display| format!("Không nén được source: {}", e);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(out).map_err(|e| fail(&e))?);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut count = 0;
    let walk = WalkDir::new(root).into_iter().filter_entry(|e| {
        e.depth() == 0 || !skipped(&e.file_name().to_string_lossy(), e.file_type().is_dir())
    });
    for entry in walk {
        let entry = entry.map_err(|e| fail(&e))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.path().strip_prefix(root).map_err(|e| fail(&e))?;
        zip.start_file(name.to_string_lossy().replace('\\', "/"), options).map_err(|e| fail(&e))?;
        let mut file = std::fs::File::open(entry.path()).map_err(|e| fail(&e))?;
        std::io::copy(&mut file, &mut zip).map_err(|e| fail(&e))?;
        count += 1;
    }
    zip.finish().map_err(|e| fail(&e))?;
    Ok(count)
}

impl AppState {
    pub fn copy_source(&self, project_id: &str) -> AppResult<String> {
        let ctx = self.project_context(project_id)?;
        // Tên theo thư mục dự án, không theo "source".
        let folder = ctx.file_path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let name = format!("{}-source-{}.zip", folder.unwrap_or_else(|| "project".into()), now_compact());
        let out = std::env::temp_dir().join(&name);
        let count = zip_folder(&ctx.root, &out)?;
        clipboard_file(&out)?;
        Ok(format!("{} ({} file)", name, count))
    }

    /// action: reveal | copy | download | delete.
    pub fn source_file_action(&self, project_id: &str, path: &str, action: &str) -> AppResult<()> {
        if path.is_empty() || !Path::new(path).components().all(|c| matches!(c, Component::Normal(_))) {
            return Err("Đường dẫn không hợp lệ.".into());
        }
        let root = self.project_context(project_id)?.root;
        let target = path.split('/').fold(root, |p, part| p.join(part));
        if !target.is_file() {
            return Err("File không còn tồn tại.".into());
        }
        match action {
            "reveal" => Command::new("explorer")
                .arg("/select,")
                .arg(&target)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "copy" => clipboard_file(&target),
            "download" => {
                let home = std::env::var_os("USERPROFILE").ok_or("Không tìm thấy thư mục người dùng.")?;
                let downloads = Path::new(&home).join("Downloads");
                let name = target.file_name().ok_or("Tên file lỗi.")?.to_string_lossy().into_owned();
                std::fs::copy(&target, unique_file_path(&downloads, &name, &now_compact()))
                    .map(|_| ())
                    .map_err(|e| format!("Không chép được: {}", e))
            }
            "delete" => trash::delete(&target).map_err(|e| format!("Không xóa được: {}", e)),
            _ => Err("Thao tác không hỗ trợ.".into()),
        }
    }

    /// Xóa cả thư mục build/ (kể cả cache) để lần sau build từ đầu.
    pub fn build_clean(&self, project_id: &str) -> AppResult<()> {
        let ctx = self.project_context(project_id)?;
        if ctx.file.source_root != crate::layout::SOURCE_DIR {
            return Err("Dự án chưa theo cấu trúc source/.".into());
        }
        let build = ctx.file_path.parent().ok_or("Thiếu thư mục dự án.")?.join("build");
        if build.is_dir() {
            std::fs::remove_dir_all(&build).map_err(|e| format!("Không xóa được build/: {}", e))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_skips_git_and_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("source");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for file in [".git/config", ".env", ".env.example", "a.txt"] {
            std::fs::write(root.join(file), "x").unwrap();
        }
        assert_eq!(zip_folder(&root, &dir.path().join("o.zip")).unwrap(), 2);
    }
}

impl AppState {
    /// Di chuyển/đổi chỗ trong dự án. Chỉ cho phép source/ và .cpd-trash/, không ghi đè.
    pub fn fs_move(&self, project_id: &str, from: &str, to: &str) -> AppResult<()> {
        let ctx = self.project_context(project_id)?;
        if ctx.file.source_root != crate::layout::SOURCE_DIR {
            return Err("Dự án chưa theo cấu trúc source/.".into());
        }
        let container = ctx.file_path.parent().ok_or("Thiếu thư mục dự án.")?;
        for path in [from, to] {
            let parts: Vec<_> = Path::new(path).components().collect();
            let inside = parts.len() > 1
                && parts.iter().all(|c| matches!(c, Component::Normal(_)))
                && (path.starts_with("source/") || path.starts_with(".cpd-trash/"))
                && !path.split('/').any(|p| p.eq_ignore_ascii_case(".git"));
            if !inside {
                return Err("Không được thao tác trên đường dẫn này.".into());
            }
        }
        purge_trash(container);
        let join = |path: &str| path.split('/').fold(container.to_path_buf(), |p, part| p.join(part));
        let (from, to) = (join(from), join(to));
        if !from.exists() {
            return Err("Mục này không còn tồn tại.".into());
        }
        if to.exists() {
            return Err("Đích đã có mục cùng tên.".into());
        }
        std::fs::create_dir_all(to.parent().ok_or("Đường dẫn lỗi.")?).map_err(|e| e.to_string())?;
        std::fs::rename(&from, &to).map_err(|e| format!("Không di chuyển được (đang mở ở nơi khác?): {}", e))
    }
}

impl AppState {
    /// Chép file log build mới nhất vào clipboard.
    pub fn copy_build_log(&self, project_id: &str) -> AppResult<String> {
        let ctx = self.project_context(project_id)?;
        let dir = ctx.file_path.parent().ok_or("Thiếu thư mục dự án.")?.join("build-logs");
        // Tên chứa thời gian nên tên lớn nhất là log mới nhất.
        let path = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "log"))
            .max()
            .ok_or("Chưa có file log nào.")?;
        clipboard_file(&path)?;
        Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    }
}

/// Xóa hẳn mục trong .cpd-trash đã quá 7 ngày (tên thư mục là thời điểm xóa, tính bằng ms).
pub fn purge_trash(container: &Path) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let folders = [".cpd-trash", ".cpd-backup"].map(|name| container.join(name));
    for entry in folders.iter().flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten()) {
        let deleted_at = entry.file_name().to_string_lossy().parse::<u128>().ok();
        if deleted_at.is_some_and(|t| now.saturating_sub(t) > 7 * 24 * 3600 * 1000) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

impl AppState {
    pub fn open_build_logs(&self, project_id: &str) -> AppResult<()> {
        let ctx = self.project_context(project_id)?;
        let dir = ctx.file_path.parent().ok_or("Thiếu thư mục dự án.")?.join("build-logs");
        std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được build-logs: {}", e))?;
        Command::new("explorer").arg(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return std::fs::copy(from, to).map(|_| ());
    }
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if !entry.file_type()?.is_symlink() {
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

impl AppState {
    /// Dán bản sao vào `folder` (tương đối với source/). Trùng tên thì thêm " - Copy".
    pub fn fs_copy(&self, project_id: &str, path: &str, folder: &str) -> AppResult<String> {
        let safe = |p: &str| {
            Path::new(p).components().all(|c| matches!(c, Component::Normal(_)))
                && !p.split('/').any(|s| s.eq_ignore_ascii_case(".git"))
        };
        if path.is_empty() || !safe(path) || !safe(folder) {
            return Err("Đường dẫn không hợp lệ.".into());
        }
        if folder == path || folder.starts_with(&format!("{}/", path)) {
            return Err("Không thể dán thư mục vào chính nó.".into());
        }
        let root = self.project_context(project_id)?.root;
        let join = |p: &str| p.split('/').filter(|s| !s.is_empty()).fold(root.clone(), |a, s| a.join(s));
        let (from, dir) = (join(path), join(folder));
        if !from.exists() || !dir.is_dir() {
            return Err("Mục nguồn hoặc thư mục đích không còn tồn tại.".into());
        }
        let name = from.file_name().ok_or("Tên lỗi.")?.to_string_lossy().into_owned();
        let (stem, ext) = match name.rfind('.') {
            Some(i) if i > 0 && from.is_file() => name.split_at(i),
            _ => (name.as_str(), ""),
        };
        let mut new_name = name.clone();
        let mut n = 1;
        while dir.join(&new_name).exists() {
            new_name = if n == 1 {
                format!("{} - Copy{}", stem, ext)
            } else {
                format!("{} - Copy ({}){}", stem, n, ext)
            };
            n += 1;
        }
        copy_tree(&from, &dir.join(&new_name)).map_err(|e| format!("Không dán được: {}", e))?;
        Ok(if folder.is_empty() { new_name } else { format!("{}/{}", folder, new_name) })
    }
}

const MAX_IMAGE: u64 = 20 * 1024 * 1024;

impl AppState {
    fn image_path(&self, project_id: &str, path: &str) -> AppResult<std::path::PathBuf> {
        let ok = !path.is_empty()
            && Path::new(path).components().all(|c| matches!(c, Component::Normal(_)))
            && !path.split('/').any(|p| p.eq_ignore_ascii_case(".git"))
            && path.rsplit('.').next().is_some_and(|e| {
                ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "svg"].contains(&e.to_lowercase().as_str())
            });
        if !ok {
            return Err("Đường dẫn ảnh không hợp lệ.".into());
        }
        Ok(path.split('/').fold(self.project_context(project_id)?.root, |a, s| a.join(s)))
    }

    pub fn read_image(&self, project_id: &str, path: &str) -> AppResult<String> {
        use base64::Engine;
        let file = self.image_path(project_id, path)?;
        if std::fs::metadata(&file).map_err(|e| e.to_string())?.len() > MAX_IMAGE {
            return Err("Ảnh lớn hơn 20 MB, hãy mở bằng phần mềm ngoài.".into());
        }
        let data = std::fs::read(file).map_err(|e| e.to_string())?;
        Ok(base64::engine::general_purpose::STANDARD.encode(data))
    }

    /// Ghi ảnh. File bị ghi đè hoặc gỡ được chép vào <dự án>/.cpd-backup/<ms>/ trước.
    pub fn write_image(
        &self,
        project_id: &str,
        path: &str,
        data: &str,
        overwrite: bool,
        remove: Option<&str>,
    ) -> AppResult<()> {
        use base64::Engine;
        let target = self.image_path(project_id, path)?;
        if target.exists() && !overwrite {
            return Err(format!("Đã có file {}. Hãy đổi tên.", path));
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())?;
        let ctx = self.project_context(project_id)?;
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let backup = ctx.file_path.parent().ok_or("Thiếu thư mục dự án.")?.join(".cpd-backup").join(millis.to_string());
        let keep = |relative: &str, file: &Path| -> AppResult<()> {
            let copy = relative.split('/').fold(backup.clone(), |a, s| a.join(s));
            std::fs::create_dir_all(copy.parent().ok_or("Đường dẫn lỗi.")?).map_err(|e| e.to_string())?;
            std::fs::copy(file, copy).map(|_| ()).map_err(|e| format!("Không backup được: {}", e))
        };
        if target.exists() {
            keep(path, &target)?;
        }
        let old = match remove {
            Some(relative) => {
                let file = self.image_path(project_id, relative)?;
                keep(relative, &file)?;
                Some(file)
            }
            None => None,
        };
        std::fs::write(&target, bytes).map_err(|e| format!("Không ghi được ảnh: {}", e))?;
        if let Some(file) = old {
            std::fs::remove_file(file).map_err(|e| format!("Không gỡ được file cũ: {}", e))?;
        }
        Ok(())
    }
}
