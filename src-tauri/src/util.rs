pub type AppResult<T> = Result<T, String>;

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn now_compact() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn path_string(path: &std::path::Path) -> String {
    path.to_string_lossy().to_string()
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn sha256_file(path: &std::path::Path) -> AppResult<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("Không mở được file {}: {}", path.display(), e))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Không đọc được file {}: {}", path.display(), e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn read_json_optional<T: serde::de::DeserializeOwned>(
    path: &std::path::Path,
) -> AppResult<Option<T>> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let value = serde_json::from_slice(&bytes).map_err(|e| {
                format!(
                    "File dữ liệu {} bị hỏng hoặc sai định dạng: {}",
                    path.display(),
                    e
                )
            })?;
            Ok(Some(value))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Không đọc được {}: {}", path.display(), e)),
    }
}

/// Ghi file nguyên tử: ghi ra file tạm cùng thư mục rồi thay thế đích.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> AppResult<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .ok_or_else(|| format!("Đường dẫn không hợp lệ: {}", path.display()))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("Không tạo được thư mục {}: {}", parent.display(), e))?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".cpd-tmp-")
        .tempfile_in(parent)
        .map_err(|e| format!("Không tạo được file tạm trong {}: {}", parent.display(), e))?;
    tmp.write_all(bytes)
        .map_err(|e| format!("Không ghi được file tạm: {}", e))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| format!("Không đồng bộ được file tạm: {}", e))?;
    tmp.persist(path)
        .map_err(|e| format!("Không ghi được {}: {}", path.display(), e.error))?;
    Ok(())
}

/// Sao chép file nguyên tử (dùng cho backup và áp dụng cập nhật).
pub fn copy_file_atomic(src: &std::path::Path, dst: &std::path::Path) -> AppResult<()> {
    let parent = dst
        .parent()
        .ok_or_else(|| format!("Đường dẫn đích không hợp lệ: {}", dst.display()))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("Không tạo được thư mục {}: {}", parent.display(), e))?;
    let mut source = std::fs::File::open(src)
        .map_err(|e| format!("Không mở được file nguồn {}: {}", src.display(), e))?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".cpd-tmp-")
        .tempfile_in(parent)
        .map_err(|e| format!("Không tạo được file tạm trong {}: {}", parent.display(), e))?;
    std::io::copy(&mut source, tmp.as_file_mut())
        .map_err(|e| format!("Không sao chép được {}: {}", src.display(), e))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| format!("Không đồng bộ được file tạm: {}", e))?;
    tmp.persist(dst)
        .map_err(|e| format!("Không ghi được {}: {}", dst.display(), e.error))?;
    Ok(())
}

pub fn write_json_atomic<T: serde::Serialize>(path: &std::path::Path, value: &T) -> AppResult<()> {
    let mut bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| format!("Không mã hóa được JSON: {}", e))?;
    bytes.push(b'\n');
    write_atomic(path, &bytes)
}

pub fn ensure_dir(path: &std::path::Path) -> AppResult<()> {
    std::fs::create_dir_all(path)
        .map_err(|e| format!("Không tạo được thư mục {}: {}", path.display(), e))
}

pub fn trim_trailing_sep(value: &str) -> String {
    let trimmed = value.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        value.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("a.txt");
        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "second");
    }

    #[test]
    fn hash_known_vector() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

static BUNDLED_GIT_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Gọi lúc khởi động: nhớ thư mục `mingit/cmd` đóng kèm app (nếu có).
pub fn use_bundled_git(resource_dir: &std::path::Path) {
    let dir = dunce::simplified(resource_dir).join("mingit").join("cmd");
    if dir.join("git.exe").is_file() {
        let _ = BUNDLED_GIT_DIR.set(dir);
    }
}

pub fn bundled_git_dir() -> Option<&'static std::path::Path> {
    BUNDLED_GIT_DIR.get().map(|p| p.as_path())
}

/// Ưu tiên Git đóng kèm; không có (bản portable, test) thì dùng Git trong PATH.
pub fn git_program() -> std::path::PathBuf {
    bundled_git_dir()
        .map(|dir| dir.join("git.exe"))
        .unwrap_or_else(|| std::path::PathBuf::from("git"))
}
