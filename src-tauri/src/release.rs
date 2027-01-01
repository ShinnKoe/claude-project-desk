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

fn is_product(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    [
        ".exe", ".msi", ".msix", ".appx", ".nupkg", ".zip", ".7z", ".appimage", ".deb", ".rpm", ".snap", ".flatpak",
        ".tar.gz", ".dmg", ".pkg", ".apk", ".aab", ".ipa", ".jar", ".war", ".whl", ".vsix", ".crx", ".xpi",
    ]
    .iter()
    .any(|ext| name.ends_with(ext))
}

/// Thư mục trung gian, không chứa sản phẩm cuối.
fn is_junk(name: &str) -> bool {
    name.ends_with("-unpacked")
        || name.ends_with(".app")
        || matches!(name, "node_modules" | "deps" | "incremental" | "obj" | ".fingerprint" | "CMakeFiles" | "intermediates" | ".git")
}

fn products_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() && !is_junk(&entry.file_name().to_string_lossy()) => products_under(&path, out),
            Ok(t) if t.is_file() && is_product(&path) => out.push(path),
            _ => {}
        }
    }
}

fn top_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_product(p))
        .collect()
}

/// Thư mục xuất riêng khai báo cho electron-builder trong package.json.
fn electron_output(build: &Path) -> Option<String> {
    let text = std::fs::read_to_string(build.join("package.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let dir = json.pointer("/build/directories/output")?.as_str()?.to_string();
    Path::new(&dir).components().all(|c| matches!(c, Component::Normal(_))).then_some(dir)
}

/// Bản đóng gói dạng thư mục (electron-packager, electron-builder --dir, Flutter).
fn unpacked(build: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for base in ["", "out", "dist", "release", "dist_electron", "build/windows/x64/runner", "build/windows/runner"] {
        for entry in std::fs::read_dir(build.join(base)).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let packed = name.ends_with("-unpacked")
                || name.contains("-win32-")
                || name.contains("-linux-")
                || (base.ends_with("runner") && name == "release");
            if packed && entry.path().is_dir() {
                files_under(&entry.path(), &mut found);
            }
        }
    }
    found
}

/// Tìm sản phẩm theo từng nhóm, nhóm đầu tiên có file thì dùng. Trả về (thư mục gốc, file).
fn find_products(build: &Path, source: &Path) -> Vec<(PathBuf, PathBuf)> {
    let custom = electron_output(build);
    let mut dirs = vec!["release", "dist", "dist_electron", "out", "publish", "build", "app/build/outputs", "bin"];
    if let Some(dir) = custom.as_deref().filter(|d| !dirs.contains(d)) {
        dirs.push(dir);
    }
    let collect_in = |dirs: &[&str]| -> Vec<(PathBuf, PathBuf)> {
        let mut all = Vec::new();
        for dir in dirs {
            let root = build.join(dir);
            let mut files = Vec::new();
            products_under(&root, &mut files);
            all.extend(files.into_iter().map(|f| (root.clone(), f)));
        }
        all
    };
    let mut found = collect_in(&dirs);
    if found.is_empty() {
        found = collect_in(&["src-tauri/target/release/bundle", "target/release/bundle"]);
    }
    if found.is_empty() {
        // Rust, Java (maven).
        for dir in ["target/release", "src-tauri/target/release", "target"] {
            let root = build.join(dir);
            found.extend(top_files(&root).into_iter().map(|f| (root.clone(), f)));
        }
    }
    if found.is_empty() {
        // Go, PyInstaller --distpath .: file mới ở gốc, không có sẵn trong source.
        found = top_files(build)
            .into_iter()
            .filter(|f| f.file_name().is_some_and(|n| !source.join(n).exists()))
            .map(|f| (build.to_path_buf(), f))
            .collect();
    }
    if found.is_empty() {
        found = unpacked(build).into_iter().map(|f| (build.to_path_buf(), f)).collect();
    }
    if found.is_empty() {
        // Web: toàn bộ dist/.
        let root = build.join("dist");
        let mut files = Vec::new();
        files_under(&root, &mut files);
        found = files.into_iter().map(|f| (root.clone(), f)).collect();
    }
    found
}

/// Tìm theo thứ tự: thư mục chứa file build, gốc, rồi các thư mục con (Windows/, Android/…).
fn locate(build: &Path, source: &Path, sub: &Path) -> Vec<(PathBuf, PathBuf)> {
    if !sub.as_os_str().is_empty() {
        let found = find_products(&build.join(sub), &source.join(sub));
        if !found.is_empty() {
            return found;
        }
    }
    let found = find_products(build, source);
    if !found.is_empty() {
        return found;
    }
    let mut all = Vec::new();
    for entry in std::fs::read_dir(build).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if entry.path().is_dir() && !is_junk(&name.to_string_lossy()) {
            all.extend(find_products(&entry.path(), &source.join(&name)));
        }
    }
    all
}

/// `sub` là thư mục (tương đối với build/) chứa file build vừa chạy.
pub fn collect(build: &Path, container: &Path, sub: &Path) -> AppResult<usize> {
    let found = locate(build, &container.join("source"), sub);
    if found.is_empty() {
        return Ok(0);
    }
    let to = container.join("release").join(now_compact());
    for (root, file) in &found {
        let mut target = to.join(file.strip_prefix(root).map_err(|e| e.to_string())?);
        if target.exists() {
            // Trùng tên giữa hai thư mục xuất: giữ nguyên đường dẫn đầy đủ.
            target = to.join(file.strip_prefix(build).map_err(|e| e.to_string())?);
        }
        std::fs::create_dir_all(target.parent().ok_or("Đường dẫn lỗi.")?).map_err(|e| e.to_string())?;
        std::fs::copy(file, &target).map_err(|e| format!("Không chép được sản phẩm: {}", e))?;
    }
    Ok(found.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_electron_forge_installer_and_skips_unpacked() {
        let dir = tempfile::tempdir().unwrap();
        let build = dir.path().join("build");
        for file in ["out/make/squirrel/App Setup.exe", "dist/win-unpacked/App.exe", "dist/index.html"] {
            let path = build.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        assert_eq!(collect(&build, dir.path(), Path::new("")).unwrap(), 1);
    }

    #[test]
    fn finds_products_inside_platform_subfolder() {
        let dir = tempfile::tempdir().unwrap();
        let build = dir.path().join("build");
        let exe = build.join("Windows/dist/LightPlayer Setup.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(exe, "x").unwrap();
        for sub in ["Windows", ""] {
            assert_eq!(collect(&build, dir.path(), Path::new(sub)).unwrap(), 1);
        }
    }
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
