//! Chạy lệnh build trong <dự án>/build, một bản đồng bộ của source/.
use crate::state::AppState;
use crate::util::AppResult;
use serde_json::json;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Component, Path};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

/// Dự án đang build -> PID (0 = đang chép file).
fn running() -> &'static Mutex<HashMap<String, u32>> {
    static RUNNING: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
    RUNNING.get_or_init(Default::default)
}

/// File log của lần build, ghi ngay từng dòng.
type LogFile = std::sync::Arc<Mutex<Option<std::fs::File>>>;

fn write_log(log: &LogFile, line: &str) {
    if let Ok(mut guard) = log.lock() {
        if let Some(file) = guard.as_mut() {
            let _ = std::io::Write::write_all(file, format!("{}\r\n", line).as_bytes());
        }
    }
}

/// Tạo <dự án>/build-logs/build-<thời gian>.log và dọn log cũ hơn 7 ngày.
fn new_log(container: &Path) -> LogFile {
    crate::tools::purge_trash(container);
    let dir = container.join("build-logs");
    let _ = std::fs::create_dir_all(&dir);
    let week = std::time::Duration::from_secs(7 * 24 * 3600);
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map(|age| age > week)
            .unwrap_or(false);
        if old && name.starts_with("build-") && name.ends_with(".log") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let path = dir.join(format!("build-{}.log", crate::util::now_compact()));
    std::sync::Arc::new(Mutex::new(std::fs::File::create(path).ok()))
}

/// Thư mục cache: không chép từ source, không xóa trong build.
fn is_cache(parent: &Path, name: &str) -> bool {
    matches!(name, "node_modules" | ".gradle" | ".venv")
        || (name == "target" && (parent.join("Cargo.toml").is_file() || parent.join("pom.xml").is_file()))
}

/// Làm `to` giống hệt `from` (trừ .git và cache); file thừa từ lần build trước bị xóa.
fn mirror(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(to)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let source = std::fs::symlink_metadata(from.join(&name)).ok();
        let is_dir = entry.file_type()?.is_dir();
        if is_cache(from, &name) || source.map(|m| m.is_dir() == is_dir).unwrap_or(false) {
            continue;
        }
        if is_dir {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type()?;
        if name == ".git" || kind.is_symlink() || is_cache(from, &name) {
            continue;
        }
        let target = to.join(&name);
        if kind.is_dir() {
            mirror(&entry.path(), &target)?;
        } else {
            let meta = entry.metadata()?;
            let same = std::fs::metadata(&target)
                .map(|old| old.len() == meta.len() && old.modified().ok() == meta.modified().ok())
                .unwrap_or(false);
            if !same {
                std::fs::copy(entry.path(), &target)?;
            }
        }
    }
    Ok(())
}

fn command_for(file: &str) -> AppResult<(&'static str, Vec<String>)> {
    let path = Path::new(file);
    if !path.components().all(|c| matches!(c, Component::Normal(_))) || file.contains(['&', '|', '<', '>', '^', '%', '"']) {
        return Err("Đường dẫn file build không hợp lệ.".into());
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
    let native = file.replace('/', "\\");
    let args = |list: &[&str]| -> Vec<String> { list.iter().map(|s| s.to_string()).collect() };
    Ok(match name.rsplit('.').next().unwrap_or("") {
        _ if name == "package.json" => ("cmd", args(&["/d", "/c", "npm install && npm run build"])),
        "bat" | "cmd" => ("cmd", args(&["/d", "/c", "call", &native])),
        "ps1" => ("powershell", args(&["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &native])),
        "py" => ("python", args(&["-u", file])),
        "sh" => ("bash", args(&[file])),
        _ => return Err("Chỉ chạy được .bat, .cmd, .ps1, .py, .sh hoặc package.json.".into()),
    })
}

/// Electron: `npm run build` thường chỉ biên dịch giao diện, script đóng gói mới tạo ra .exe.
fn electron_script(dir: &Path) -> Option<&'static str> {
    let text = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let electron = ["dependencies", "devDependencies"]
        .iter()
        .any(|key| json.get(key).and_then(|d| d.get("electron")).is_some());
    let scripts = json.get("scripts")?;
    ["dist:win", "build:win", "dist", "make", "package:win", "package"]
        .into_iter()
        .find(|name| electron && scripts.get(name).is_some())
}

fn pipe(app: AppHandle, project_id: String, log: LogFile, stream: impl Read + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        for line in BufReader::new(stream).split(b'\n').map_while(Result::ok) {
            let text = String::from_utf8_lossy(&line).trim_end().to_string();
            write_log(&log, &text);
            let _ = app.emit("build://line", json!({ "projectId": project_id, "line": text }));
        }
    })
}

impl AppState {
    pub fn build_start(&self, app: AppHandle, project_id: &str, file: &str) -> AppResult<()> {
        let ctx = self.project_context(project_id)?;
        if ctx.file.source_root != crate::layout::SOURCE_DIR {
            return Err("Hãy chuyển dự án sang cấu trúc source/ trước khi build.".into());
        }
        let (program, args) = command_for(file)?;
        let source = ctx.root.clone();
        let script = source.join(file);
        if !script.is_file() {
            return Err(format!("Không tìm thấy {}.", file));
        }
        let mut build = source.parent().ok_or("Thiếu thư mục dự án.")?.join("build");
        // package.json nằm trong thư mục con thì chạy tại đó.
        let sub = Path::new(file).parent().map(Path::to_path_buf).unwrap_or_default();
        {
            let mut map = running().lock().map_err(|_| "Bộ build bị khóa.".to_string())?;
            if map.contains_key(project_id) {
                return Err("Dự án này đang build.".into());
            }
            map.insert(project_id.to_string(), 0);
        }
        let id = project_id.to_string();
        let log = new_log(source.parent().ok_or("Thiếu thư mục dự án.")?);
        let package = file.ends_with("package.json");
        std::thread::spawn(move || {
            let say = |line: String| {
                write_log(&log, &line);
                let _ = app.emit("build://line", json!({ "projectId": id, "line": line }));
            };
            let result = (|| -> AppResult<i32> {
                say("Đang đồng bộ source/ sang build/…".into());
                let lock = |root: &Path| std::fs::read(root.join("package-lock.json")).ok();
                if build.join("node_modules").is_dir() && lock(&source) != lock(&build) {
                    let _ = std::fs::remove_dir_all(build.join("node_modules"));
                }
                mirror(&source, &build).map_err(|e| format!("Không chép được source: {}", e))?;
                for bundle in ["target/release/bundle", "src-tauri/target/release/bundle"] {
                    let _ = std::fs::remove_dir_all(build.join(bundle));
                }
                if package {
                    build = build.join(&sub);
                }
                let mut args = args;
                if package {
                    if let Some(script) = electron_script(&build) {
                        say(format!("Dự án Electron: chạy thêm script đóng gói “{}”.", script));
                        args = vec!["/d".into(), "/c".into(), format!("npm install && npm run {}", script)];
                    }
                }
                say(format!("> {} {}", program, args.join(" ")));
                let mut command = Command::new(program);
                command
                    .args(&args)
                    .current_dir(&build)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    command.creation_flags(0x0800_0000); // không mở cửa sổ console
                }
                let mut child = command
                    .spawn()
                    .map_err(|e| format!("Không chạy được {} (đã cài chưa?): {}", program, e))?;
                if let Ok(mut map) = running().lock() {
                    match map.get_mut(&id) {
                        Some(pid) => *pid = child.id(),
                        None => {
                            let _ = child.kill(); // đã bấm Dừng lúc đang chép
                        }
                    }
                }
                let readers = [
                    child.stdout.take().map(|s| pipe(app.clone(), id.clone(), log.clone(), s)),
                    child.stderr.take().map(|s| pipe(app.clone(), id.clone(), log.clone(), s)),
                ];
                let status = child.wait().map_err(|e| e.to_string())?;
                for reader in readers.into_iter().flatten() {
                    let _ = reader.join();
                }
                let code = status.code().unwrap_or(-1);
                if code == 0 {
                    // Gom từ gốc build/, kể cả khi lệnh chạy trong thư mục con.
                    let container = source.parent().ok_or("Thiếu thư mục dự án.")?;
                    let root = container.join("build");
                    let count = crate::release::collect(&root, container, &sub)?;
                    if count == 0 {
                        say("Không thấy sản phẩm trong build/ (đã tìm release/, dist/, out/, bin/… kể cả thư mục con).".into());
                    }
                    say(format!("Đã gom {} file sản phẩm vào release/.", count));
                }
                Ok(code)
            })();
            if let Ok(mut map) = running().lock() {
                map.remove(&id);
            }
            let code = result.unwrap_or_else(|e| {
                say(e);
                -1
            });
            let _ = app.emit("build://done", json!({ "projectId": id, "code": code }));
        });
        Ok(())
    }

    pub fn build_stop(&self, project_id: &str) {
        let pid = running().lock().ok().and_then(|mut map| {
            let pid = map.get(project_id).copied();
            if pid == Some(0) {
                map.remove(project_id);
            }
            pid
        });
        if let Some(pid) = pid.filter(|p| *p != 0) {
            let mut kill = Command::new("taskkill");
            kill.args(["/T", "/F", "/PID", &pid.to_string()]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                kill.creation_flags(0x0800_0000);
            }
            let _ = kill.status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_removes_stale_output_and_keeps_cache() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("source"), dir.path().join("build"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("a.py"), "x").unwrap();
        std::fs::create_dir_all(to.join("dist")).unwrap();
        std::fs::create_dir_all(to.join("node_modules")).unwrap();
        mirror(&from, &to).unwrap();
        assert!(to.join("a.py").is_file());
        assert!(!to.join("dist").exists());
        assert!(to.join("node_modules").is_dir());
    }

    #[test]
    fn rejects_paths_outside_source() {
        assert!(command_for("../x.bat").is_err());
        assert!(command_for("build-setup.bat").is_ok());
    }
}
