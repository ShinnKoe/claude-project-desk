use crate::paths::{
    is_git_path, is_protected_write, normalize_relative, resolve_read, resolve_write,
    PROJECT_FILE_NAME,
};
use crate::state::AppState;
use crate::util::{sha256_bytes, write_atomic, AppResult};
use serde::Serialize;
use std::io::Write;
use std::path::Path;
use walkdir::WalkDir;

const MAX_TEXT_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TREE_NODES: usize = 5000;
const MAX_TREE_DEPTH: usize = 12;
const MAX_SEARCH_RESULTS: usize = 200;
const MAX_SEARCH_FILE_BYTES: u64 = 1024 * 1024;
const MAX_SEARCH_FILES: usize = 20_000;

const IGNORED_DIRS: [&str; 19] = [
    ".git",
    "node_modules",
    "target",
    "dist",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".parcel-cache",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".gradle",
    ".idea",
    ".cache",
    "coverage",
    ".DS_Store",
];

const IGNORED_FILES: [&str; 2] = [".DS_Store", "Thumbs.db"];

pub fn is_ignored_dir(name: &str) -> bool {
    IGNORED_DIRS.iter().any(|ignored| name.eq_ignore_ascii_case(ignored))
}

fn is_ignored_file(name: &str) -> bool {
    IGNORED_FILES.iter().any(|ignored| name.eq_ignore_ascii_case(ignored))
}

#[derive(Clone, Debug, Serialize)]
pub struct FileNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub children: Vec<FileNode>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileTree {
    pub nodes: Vec<FileNode>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TextFile {
    pub path: String,
    pub content: String,
    pub size: u64,
    pub modified_ms: i64,
    pub hash: String,
    pub line_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchMatch {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub preview: String,
}

fn build_tree(
    dir: &Path,
    prefix: &str,
    depth: usize,
    count: &mut usize,
    truncated: &mut bool,
) -> AppResult<Vec<FileNode>> {
    if depth == 0 {
        *truncated = true;
        return Ok(Vec::new());
    }
    let read_dir = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return Ok(Vec::new()),
    };
    let mut raw: Vec<(String, std::fs::FileType, u64)> = Vec::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case(PROJECT_FILE_NAME) || is_ignored_file(&name) {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        let is_dir = file_type.is_dir();
        if is_dir && is_ignored_dir(&name) {
            continue;
        }
        if !is_dir && !file_type.is_file() {
            continue;
        }
        let size = if is_dir {
            0
        } else {
            entry.metadata().map(|m| m.len()).unwrap_or(0)
        };
        raw.push((name, file_type, size));
    }
    raw.sort_by(|a, b| {
        let a_dir = a.1.is_dir();
        let b_dir = b.1.is_dir();
        b_dir
            .cmp(&a_dir)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut nodes = Vec::new();
    for (name, file_type, size) in raw {
        if *count >= MAX_TREE_NODES {
            *truncated = true;
            break;
        }
        *count += 1;
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{}/{}", prefix, name)
        };
        if file_type.is_dir() {
            let children = build_tree(&dir.join(&name), &rel, depth - 1, count, truncated)?;
            nodes.push(FileNode {
                name,
                path: rel,
                is_dir: true,
                size: 0,
                children,
            });
        } else {
            nodes.push(FileNode {
                name,
                path: rel,
                is_dir: false,
                size,
                children: Vec::new(),
            });
        }
    }
    Ok(nodes)
}

fn binary_bytes(bytes: &[u8]) -> bool {
    let probe = &bytes[..bytes.len().min(8192)];
    probe.contains(&0)
}

fn is_binary_file(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return true;
    };
    let mut buf = [0u8; 8192];
    let Ok(n) = file.read(&mut buf) else {
        return true;
    };
    buf[..n].contains(&0)
}

fn modified_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl AppState {
    pub fn list_tree(&self, project_id: &str) -> AppResult<FileTree> {
        let ctx = self.project_context(project_id)?;
        let mut count = 0usize;
        let mut truncated = false;
        let nodes = build_tree(&ctx.root, "", MAX_TREE_DEPTH, &mut count, &mut truncated)?;
        Ok(FileTree { nodes, truncated })
    }

    pub fn read_text_file(&self, project_id: &str, rel_path: &str) -> AppResult<TextFile> {
        let ctx = self.project_context(project_id)?;
        let rel = normalize_relative(rel_path)?;
        if is_git_path(&rel) {
            return Err("Không cho phép mở file trong thư mục .git.".into());
        }
        let path = resolve_read(&ctx.root, &rel)?;
        let meta = std::fs::metadata(&path)
            .map_err(|e| format!("Không đọc được thông tin file '{}': {}", rel, e))?;
        if !meta.is_file() {
            return Err(format!("'{}' không phải là file.", rel));
        }
        if meta.len() > MAX_TEXT_FILE_BYTES {
            return Err(format!(
                "File '{}' lớn hơn giới hạn trình soạn thảo ({} MB).",
                rel,
                MAX_TEXT_FILE_BYTES / (1024 * 1024)
            ));
        }
        let bytes = std::fs::read(&path)
            .map_err(|e| format!("Không đọc được file '{}': {}", rel, e))?;
        if binary_bytes(&bytes) {
            return Err(format!("File '{}' là file nhị phân, không mở trong trình soạn thảo văn bản.", rel));
        }
        let content = String::from_utf8(bytes)
            .map_err(|_| format!("File '{}' không phải UTF-8. Hãy chuyển sang UTF-8 để sửa trong ứng dụng.", rel))?;
        let line_count = content.lines().count();
        let hash = sha256_bytes(content.as_bytes());
        Ok(TextFile {
            path: rel,
            content,
            size: meta.len(),
            modified_ms: modified_ms(&meta),
            hash,
            line_count,
        })
    }

    pub fn save_text_file(
        &self,
        project_id: &str,
        rel_path: &str,
        content: &str,
        expected_hash: Option<&str>,
    ) -> AppResult<TextFile> {
        let ctx = self.project_context(project_id)?;
        let rel = normalize_relative(rel_path)?;
        if is_protected_write(&rel) {
            return Err("Không được ghi vào .git hoặc file project .claude-project.json.".into());
        }
        let path = resolve_write(&ctx.root, &rel)?;
        let exists = path.is_file();
        if exists {
            let current_hash = crate::util::sha256_file(&path)?;
            match expected_hash {
                Some(expected) if expected != current_hash => {
                    return Err(format!(
                        "CONFLICT: File '{}' đã thay đổi bên ngoài kể từ lúc mở. Hãy chọn ghi đè hoặc tải lại bản mới.",
                        rel
                    ));
                }
                _ => {}
            }
        } else if expected_hash.is_some() {
            return Err(format!(
                "CONFLICT: File '{}' đã bị xóa hoặc di chuyển bên ngoài kể từ lúc mở.",
                rel
            ));
        }
        write_atomic(&path, content.as_bytes())?;
        self.read_text_file(project_id, &rel)
    }

    pub fn create_entry(&self, project_id: &str, rel_path: &str, is_dir: bool) -> AppResult<()> {
        let ctx = self.project_context(project_id)?;
        let rel = normalize_relative(rel_path)?;
        if is_protected_write(&rel) {
            return Err("Không được tạo file/thư mục trong .git hoặc trùng tên file project.".into());
        }
        let path = resolve_write(&ctx.root, &rel)?;
        if path.exists() {
            return Err(format!("'{}' đã tồn tại.", rel));
        }
        if is_dir {
            std::fs::create_dir_all(&path)
                .map_err(|e| format!("Không tạo được thư mục '{}': {}", rel, e))?;
        } else {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Không tạo được thư mục cha: {}", e))?;
            }
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| format!("Không tạo được file '{}': {}", rel, e))?;
            file.write_all(b"")
                .map_err(|e| format!("Không ghi được file '{}': {}", rel, e))?;
        }
        Ok(())
    }

    pub fn search_project(
        &self,
        project_id: &str,
        query: &str,
        case_sensitive: bool,
    ) -> AppResult<Vec<SearchMatch>> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let ctx = self.project_context(project_id)?;
        let needle = if case_sensitive {
            query.to_string()
        } else {
            query.to_lowercase()
        };
        let mut results = Vec::new();
        let mut files_scanned = 0usize;
        let walker = WalkDir::new(&ctx.root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
                let name = entry.file_name().to_string_lossy();
                if entry.file_type().is_dir() {
                    !is_ignored_dir(&name)
                } else {
                    !is_ignored_file(&name)
                        && !name.eq_ignore_ascii_case(PROJECT_FILE_NAME)
                }
            });
        'outer: for entry in walker.flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            files_scanned += 1;
            if files_scanned > MAX_SEARCH_FILES {
                break;
            }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > MAX_SEARCH_FILE_BYTES {
                continue;
            }
            if is_binary_file(path) {
                continue;
            }
            let Ok(bytes) = std::fs::read(path) else { continue };
            let content = String::from_utf8_lossy(&bytes);
            let Ok(rel) = path.strip_prefix(&ctx.root) else { continue };
            let rel_str = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            for (line_index, line) in content.lines().enumerate() {
                let haystack = if case_sensitive {
                    line.to_string()
                } else {
                    line.to_lowercase()
                };
                if let Some(byte_index) = haystack.find(&needle) {
                    let column = haystack[..byte_index].chars().count() + 1;
                    let mut preview = line.trim().to_string();
                    if preview.chars().count() > 240 {
                        preview = preview.chars().take(240).collect::<String>() + "…";
                    }
                    results.push(SearchMatch {
                        path: rel_str.clone(),
                        line: line_index + 1,
                        column,
                        preview,
                    });
                    if results.len() >= MAX_SEARCH_RESULTS {
                        break 'outer;
                    }
                }
            }
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::path_string;

    fn project_fixture() -> (tempfile::TempDir, AppState, String, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::load(&dir.path().join("appdata")).unwrap();
        let parent = dir.path().join("projects");
        std::fs::create_dir_all(&parent).unwrap();
        let view = state
            .create_project("Demo", &path_string(&parent), None)
            .unwrap();
        let root = std::path::PathBuf::from(&view.source_path);
        (dir, state, view.id, root)
    }

    #[test]
    fn tree_hides_ignored_and_metadata_files_and_sorts_dirs_first() {
        let (_dir, state, id, root) = project_fixture();
        std::fs::create_dir_all(root.join("src").join("components")).unwrap();
        std::fs::create_dir_all(root.join("node_modules").join("x")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join("README.md"), "hi").unwrap();
        std::fs::write(root.join("src").join("main.ts"), "x").unwrap();
        std::fs::write(root.join("node_modules").join("x").join("a.js"), "x").unwrap();
        std::fs::write(root.join(".git").join("config"), "x").unwrap();
        let tree = state.list_tree(&id).unwrap();
        let names: Vec<&str> = tree.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names[0], "src");
        assert!(names.contains(&"README.md"));
        assert!(!names.contains(&"node_modules"));
        assert!(!names.contains(&".git"));
        assert!(!names.contains(&PROJECT_FILE_NAME));
        assert_eq!(tree.nodes[0].children[0].name, "components");
    }

    #[test]
    fn read_save_roundtrip_and_conflict_detection() {
        let (_dir, state, id, root) = project_fixture();
        std::fs::write(root.join("a.txt"), "hello").unwrap();
        let file = state.read_text_file(&id, "a.txt").unwrap();
        assert_eq!(file.content, "hello");
        let saved = state
            .save_text_file(&id, "a.txt", "hello world", Some(&file.hash))
            .unwrap();
        assert_eq!(saved.content, "hello world");
        assert_ne!(saved.hash, file.hash);
        // Hash cũ -> conflict
        let err = state
            .save_text_file(&id, "a.txt", "other", Some(&file.hash))
            .unwrap_err();
        assert!(err.starts_with("CONFLICT:"));
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "hello world");
        // expected None -> ghi đè được (người dùng chọn ghi đè)
        state.save_text_file(&id, "a.txt", "forced", None).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "forced");
    }

    #[test]
    fn new_file_can_be_saved_but_existing_file_needs_no_expected_hash_to_create() {
        let (_dir, state, id, root) = project_fixture();
        let saved = state.save_text_file(&id, "notes/new.md", "# New", None).unwrap();
        assert_eq!(saved.content, "# New");
        assert!(root.join("notes").join("new.md").is_file());
        assert!(state
            .save_text_file(&id, "notes/ghost.md", "x", Some("deadbeef"))
            .unwrap_err()
            .starts_with("CONFLICT:"));
    }

    #[test]
    fn binary_and_oversize_files_are_rejected() {
        let (_dir, state, id, root) = project_fixture();
        std::fs::write(root.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
        assert!(state.read_text_file(&id, "bin.dat").unwrap_err().contains("nhị phân"));
        let big = vec![b'a'; (MAX_TEXT_FILE_BYTES + 1) as usize];
        std::fs::write(root.join("big.txt"), big).unwrap();
        assert!(state.read_text_file(&id, "big.txt").unwrap_err().contains("giới hạn"));
    }

    #[test]
    fn protected_paths_cannot_be_written() {
        let (_dir, state, id, root) = project_fixture();
        assert!(state.save_text_file(&id, ".git/config", "x", None).is_err());
        assert!(state
            .save_text_file(&id, PROJECT_FILE_NAME, "{}", None)
            .is_err());
        assert!(state.create_entry(&id, ".git/hooks/x", false).is_err());
        assert_eq!(
            std::fs::read_to_string(root.parent().unwrap().join(PROJECT_FILE_NAME)).unwrap().contains("claude-project-desk"),
            true
        );
    }

    #[test]
    fn create_entry_creates_files_and_dirs() {
        let (_dir, state, id, root) = project_fixture();
        state.create_entry(&id, "src/lib", true).unwrap();
        state.create_entry(&id, "src/lib/util.ts", false).unwrap();
        assert!(root.join("src").join("lib").join("util.ts").is_file());
        assert!(state.create_entry(&id, "src/lib/util.ts", false).is_err());
    }

    #[test]
    fn search_finds_matches_and_skips_dependencies() {
        let (_dir, state, id, root) = project_fixture();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("node_modules").join("pkg")).unwrap();
        std::fs::write(root.join("src").join("a.ts"), "const x = 1;\n// Hello World\n").unwrap();
        std::fs::write(root.join("node_modules").join("pkg").join("index.js"), "Hello World").unwrap();
        let matches = state.search_project(&id, "hello", false).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].path, "src/a.ts");
        assert_eq!(matches[0].line, 2);
        assert_eq!(matches[0].column, 4);
        assert!(state.search_project(&id, "hello", true).unwrap().is_empty());
        let matches = state.search_project(&id, "Hello World", true).unwrap();
        assert_eq!(matches.len(), 1);
        assert!(state.search_project(&id, "   ", false).unwrap().is_empty());
    }
}
