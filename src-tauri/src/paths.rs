use crate::util::{sha256_file, AppResult};
use std::path::{Path, PathBuf};

pub const PROJECT_FILE_NAME: &str = ".claude-project.json";

const RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn reserved_base(component: &str) -> bool {
    let base = component.split('.').next().unwrap_or(component).trim_end();
    RESERVED_NAMES
        .iter()
        .any(|reserved| base.eq_ignore_ascii_case(reserved))
}

/// Kiểm tra một thành phần đường dẫn có hợp lệ trên Windows hay không.
pub fn validate_component(component: &str) -> AppResult<()> {
    if component.is_empty() {
        return Err("Đường dẫn chứa thành phần rỗng.".into());
    }
    if component == "." || component == ".." {
        return Err("Đường dẫn không được chứa '.' hoặc '..'.".into());
    }
    if component.ends_with('.') || component.ends_with(' ') {
        return Err(format!(
            "Tên '{}' không hợp lệ trên Windows (không được kết thúc bằng dấu chấm hoặc khoảng trắng).",
            component
        ));
    }
    if component.chars().any(|c| {
        c < '\u{20}' || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\')
    }) {
        return Err(format!(
            "Tên '{}' chứa ký tự không hợp lệ trên Windows.",
            component
        ));
    }
    if reserved_base(component) {
        return Err(format!(
            "Tên '{}' là tên dành riêng của Windows.",
            component
        ));
    }
    Ok(())
}

/// Chuẩn hóa đường dẫn tương đối (dùng '/' trong JSON) và chặn mọi dạng thoát thư mục.
pub fn normalize_relative(input: &str) -> AppResult<String> {
    if input.trim().is_empty() {
        return Err("Đường dẫn rỗng.".into());
    }
    if input.contains('\0') {
        return Err("Đường dẫn chứa ký tự NUL.".into());
    }
    // Không tự cắt khoảng trắng cuối: "a/b " là tên không hợp lệ trên Windows và phải bị từ chối.
    let unified = input.replace('\\', "/");
    if unified.starts_with('/') {
        return Err("Chỉ chấp nhận đường dẫn tương đối, không chấp nhận đường dẫn tuyệt đối.".into());
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in unified.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("Đường dẫn không được chứa '..' (thoát ra ngoài thư mục dự án).".into());
        }
        validate_component(part)?;
        parts.push(part);
    }
    if parts.is_empty() {
        return Err("Đường dẫn rỗng.".into());
    }
    let rel = parts.join("/");
    if rel.len() > 400 {
        return Err("Đường dẫn quá dài.".into());
    }
    Ok(rel)
}

pub fn has_component(rel: &str, name: &str) -> bool {
    rel.split('/').any(|part| part.eq_ignore_ascii_case(name))
}

pub fn is_git_path(rel: &str) -> bool {
    has_component(rel, ".git")
}

pub fn is_project_file_name(name: &str) -> bool {
    name.eq_ignore_ascii_case(PROJECT_FILE_NAME)
}

pub fn is_protected_write(rel: &str) -> bool {
    if is_git_path(rel) {
        return true;
    }
    rel.split('/').any(is_project_file_name)
}

pub fn canonical_root(root: &Path) -> AppResult<PathBuf> {
    let canon = dunce::canonicalize(root)
        .map_err(|e| format!("Không truy cập được thư mục dự án {}: {}", root.display(), e))?;
    if !canon.is_dir() {
        return Err(format!("{} không phải là thư mục.", root.display()));
    }
    Ok(canon)
}

/// Trả về đường dẫn tuyệt đối đã kiểm tra cho thao tác đọc.
pub fn resolve_read(root: &Path, rel: &str) -> AppResult<PathBuf> {
    let rel = normalize_relative(rel)?;
    if is_git_path(&rel) {
        return Err("Không cho phép truy cập thư mục .git qua trình soạn thảo.".into());
    }
    let root_canon = canonical_root(root)?;
    let joined = root_canon.join(&rel);
    let canon = dunce::canonicalize(&joined)
        .map_err(|_| format!("Không tìm thấy '{}' trong dự án.", rel))?;
    if !canon.starts_with(&root_canon) {
        return Err(format!("Đường dẫn '{}' nằm ngoài thư mục dự án.", rel));
    }
    Ok(canon)
}

/// Trả về đường dẫn an toàn để ghi file: mọi thành phần đã tồn tại phải nằm trong root
/// (kể cả sau khi giải quyết symlink); các thành phần chưa tồn tại sẽ được tạo sau.
pub fn resolve_write(root: &Path, rel: &str) -> AppResult<PathBuf> {
    let rel = normalize_relative(rel)?;
    if is_git_path(&rel) {
        return Err("Không được ghi vào thư mục .git.".into());
    }
    if is_protected_write(&rel) {
        return Err("Không được ghi đè file project (.claude-project.json).".into());
    }
    let root_canon = canonical_root(root)?;
    let comps: Vec<&str> = rel.split('/').collect();
    let mut cur = root_canon.clone();
    for (index, comp) in comps.iter().enumerate() {
        let next = cur.join(comp);
        let is_last = index == comps.len() - 1;
        match std::fs::symlink_metadata(&next) {
            Ok(_) => {
                let canon = dunce::canonicalize(&next)
                    .map_err(|e| format!("Không truy cập được '{}': {}", next.display(), e))?;
                if !canon.starts_with(&root_canon) {
                    return Err(format!(
                        "Đường dẫn '{}' thoát ra ngoài thư mục dự án qua symlink.",
                        rel
                    ));
                }
                if is_last {
                    if canon.is_dir() {
                        return Err(format!("'{}' là thư mục, không thể ghi như file.", rel));
                    }
                    return Ok(canon);
                }
                if !canon.is_dir() {
                    return Err(format!(
                        "'{}' không phải thư mục nên không thể tạo '{}'.",
                        comps[..=index].join("/"),
                        rel
                    ));
                }
                cur = canon;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut target = cur;
                for rest in &comps[index..] {
                    target.push(rest);
                }
                return Ok(target);
            }
            Err(e) => {
                return Err(format!("Không kiểm tra được '{}': {}", next.display(), e));
            }
        }
    }
    Err(format!("Đường dẫn '{}' không hợp lệ.", rel))
}

/// Tên file an toàn từ tên gợi ý (URL, tiêu đề...).
pub fn sanitize_file_name(raw: &str, fallback: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let base = base.trim_matches('"');
    let mut cleaned: String = base
        .chars()
        .map(|c| {
            if c < '\u{20}' || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\') {
                '_'
            } else {
                c
            }
        })
        .collect();
    cleaned = cleaned.trim_end_matches(['.', ' ']).to_string();
    while cleaned.starts_with('.') && cleaned.trim_matches('.').is_empty() {
        cleaned.pop();
    }
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        cleaned = fallback.to_string();
    }
    // Tách phần mở rộng để cắt ngắn phần tên, giữ đuôi file.
    let (stem, ext) = split_name_ext(&cleaned);
    let mut stem: String = stem.to_string();
    if stem.chars().count() > 110 {
        stem = stem.chars().take(110).collect::<String>().trim_end().to_string();
    }
    if stem.is_empty() {
        stem = fallback.to_string();
    }
    if reserved_base(&stem) {
        stem = format!("_{}", stem);
    }
    let mut out = if ext.is_empty() {
        stem
    } else {
        format!("{}.{}", stem, ext)
    };
    if out.len() > 180 {
        out = out.chars().take(180).collect();
    }
    if out.ends_with('.') || out.ends_with(' ') {
        out = out.trim_end_matches(['.', ' ']).to_string();
    }
    if out.is_empty() {
        fallback.to_string()
    } else {
        out
    }
}

/// Tách tên và phần mở rộng: "archive.tar.gz" -> ("archive.tar", "gz").
pub fn split_name_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(index) if index > 0 && index + 1 < name.len() => (&name[..index], &name[index + 1..]),
        _ => (name, ""),
    }
}

/// Tên thư mục project từ tên project.
pub fn folder_name_from_project(name: &str) -> String {
    let mapped: String = name
        .trim()
        .chars()
        .map(|c| {
            if c < '\u{20}' || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut out = mapped
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .trim_matches(['-', '.', ' '])
        .to_string();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let out = out.trim_matches(['-', '.', ' ']).to_string();
    let mut out = if out.is_empty() {
        "project".to_string()
    } else {
        out
    };
    if reserved_base(&out) {
        out = format!("_{}", out);
    }
    if out.chars().count() > 64 {
        out = out.chars().take(64).collect::<String>().trim_end_matches(['-', '.', ' ']).to_string();
    }
    if out.is_empty() {
        "project".into()
    } else {
        out
    }
}

/// Tạo đường dẫn file không trùng. Nếu trùng tên, chèn thời gian vào tên.
pub fn unique_file_path(dir: &Path, filename: &str, timestamp: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = split_name_ext(filename);
    let with_ext = |base: &str| {
        if ext.is_empty() {
            base.to_string()
        } else {
            format!("{}.{}", base, ext)
        }
    };
    let stamped = with_ext(&format!("{} ({})", stem, timestamp));
    let mut candidate = dir.join(&stamped);
    if !candidate.exists() {
        return candidate;
    }
    let mut counter = 1u32;
    loop {
        let name = with_ext(&format!("{} ({}-{})", stem, timestamp, counter));
        candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

pub fn file_sha256_or_none(path: &Path) -> Option<String> {
    if path.is_file() {
        sha256_file(path).ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_reject_escape_attempts() {
        for bad in [
            "../secret.txt",
            "a/../../secret.txt",
            "/etc/passwd",
            "C:\\Windows\\win.ini",
            "a/C:/b",
            "a//../../b",
            "",
            "   ",
            "a/\0b",
        ] {
            assert!(normalize_relative(bad).is_err(), "phải từ chối: {bad:?}");
        }
    }

    #[test]
    fn relative_paths_are_normalized() {
        assert_eq!(normalize_relative("src\\main.ts").unwrap(), "src/main.ts");
        assert_eq!(normalize_relative("./src//a/./b.txt").unwrap(), "src/a/b.txt");
        assert_eq!(normalize_relative("bài tập/tiếng việt.md").unwrap(), "bài tập/tiếng việt.md");
    }

    #[test]
    fn reject_windows_reserved_and_invalid_names() {
        for bad in ["CON", "src/nul.txt", "a/b.", "a/b ", "a/b:c", "a/b?c"] {
            assert!(normalize_relative(bad).is_err(), "phải từ chối: {bad:?}");
        }
    }

    #[test]
    fn write_resolution_blocks_symlink_escape() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let outside_file = outside.path().join("outside.txt");
        std::fs::write(&outside_file, "outside").unwrap();
        let project = root.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        #[cfg(windows)]
        {
            let link = project.join("escape.txt");
            // Môi trường không bật Developer Mode/không có quyền tạo symlink (lỗi 1314) thì bỏ qua
            // phần kiểm tra symlink; các kiểm tra thoát thư mục khác vẫn chạy bình thường.
            if std::os::windows::fs::symlink_file(&outside_file, &link).is_ok() {
                assert!(resolve_write(&project, "escape.txt").is_err());
                let _ = std::fs::remove_file(link);
            }
        }
        #[cfg(unix)]
        {
            let link = project.join("escape.txt");
            std::os::unix::fs::symlink(&outside_file, &link).unwrap();
            assert!(resolve_write(&project, "escape.txt").is_err());
            let _ = std::fs::remove_file(link);
        }
        // Dù không tạo được symlink, các đường dẫn thoát bằng '..' vẫn bị chặn.
        assert!(resolve_write(&project, "../outside.txt").is_err());
        let _ = outside;
    }

    #[test]
    fn write_resolution_allows_new_nested_file() {
        let root = tempfile::tempdir().unwrap();
        let path = resolve_write(root.path(), "new/dir/file.txt").unwrap();
        assert!(path.starts_with(dunce::canonicalize(root.path()).unwrap()));
        assert!(path.ends_with("file.txt"));
    }

    #[test]
    fn unique_names_append_timestamp_without_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("report.zip"), b"old").unwrap();
        let next = unique_file_path(dir.path(), "report.zip", "20261227-120000");
        assert_eq!(next.file_name().unwrap().to_string_lossy(), "report (20261227-120000).zip");
        std::fs::write(&next, b"new").unwrap();
        let third = unique_file_path(dir.path(), "report.zip", "20261227-120000");
        assert_eq!(
            third.file_name().unwrap().to_string_lossy(),
            "report (20261227-120000-1).zip"
        );
    }

    #[test]
    fn sanitize_filenames() {
        assert_eq!(sanitize_file_name("..\\..\\evil?.zip", "download.bin"), "evil_.zip");
        assert_eq!(sanitize_file_name("CON.txt", "download.bin"), "_CON.txt");
        assert_eq!(sanitize_file_name("   ", "download.bin"), "download.bin");
        assert_eq!(sanitize_file_name("báo cáo (final).pdf", "download.bin"), "báo cáo (final).pdf");
        assert!(!sanitize_file_name(&"a".repeat(400), "download.bin").is_empty());
    }

    #[test]
    fn folder_names_are_safe() {
        assert_eq!(folder_name_from_project("My App: v2"), "My-App-v2");
        assert_eq!(folder_name_from_project("   "), "project");
        assert_eq!(folder_name_from_project("CON"), "_CON");
    }
}
