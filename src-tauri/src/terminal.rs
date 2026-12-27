use crate::state::AppState;
use crate::util::{ensure_dir, write_atomic, AppResult};
use base64::Engine;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TerminalEvent {
    Data { data: String },
    Exit { message: Option<String> },
}

pub struct TerminalHandle {
    master: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    alive: Arc<AtomicBool>,
}

impl TerminalHandle {
    fn shutdown(&mut self) {
        if self.alive.swap(false, Ordering::SeqCst) {
            let _ = self.killer.kill();
        }
    }
}

impl Drop for TerminalHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Cấu hình Git chỉ dùng cho terminal trong app. File không chứa token (token nằm trong biến môi trường).
/// `helper =` rỗng tắt Git Credential Manager riêng cho github.com.
const TERMINAL_GIT_CONFIG: &str = r#"[credential "https://github.com"]
	helper =
	helper = "!f() { if test \"$1\" = get; then echo username=x-access-token; echo \"password=$CPD_GIT_TOKEN\"; fi; }; f"
"#;

fn pty_size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(4, 300),
        cols: cols.clamp(20, 500),
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl AppState {
    /// Mở một terminal PowerShell thật (ConPTY) tại thư mục gốc dự án.
    /// `terminal_id` trả về chính là `project_id` (mỗi dự án một terminal).
    pub fn terminal_start(
        &self,
        project_id: &str,
        cols: u16,
        rows: u16,
        on_event: Channel<TerminalEvent>,
    ) -> AppResult<String> {
        let ctx = self.project_context(project_id)?;
        let token = self.active_github_token().ok();
        let identity = {
            let inner = self.lock_inner()?;
            inner
                .github
                .active_account_id
                .as_ref()
                .and_then(|id| inner.github.accounts.iter().find(|a| &a.id == id))
                .map(|a| a.identity())
        };
        let mut terminals = self
            .terminals
            .lock()
            .map_err(|_| "Bộ quản lý terminal bị khóa.".to_string())?;
        if let Some(mut old) = terminals.remove(project_id) {
            old.shutdown();
        }

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(pty_size(cols, rows))
            .map_err(|e| format!("Không tạo được pseudo-terminal: {}", e))?;

        let mut cmd = CommandBuilder::new("powershell.exe");
        cmd.args(["-NoLogo"]);
        cmd.cwd(&ctx.root);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        if let Some(git_dir) = crate::util::bundled_git_dir() {
            let path = std::env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{};{}", git_dir.display(), path));
        }
        if let Some((name, email)) = identity {
            for (key, value) in [("NAME", name), ("EMAIL", email)] {
                cmd.env(format!("GIT_AUTHOR_{}", key), &value);
                cmd.env(format!("GIT_COMMITTER_{}", key), &value);
            }
        }
        if let Some(token) = token {
            let dir = self.app_data_dir.join("bin");
            ensure_dir(&dir)?;
            let config = dir.join("terminal.gitconfig");
            write_atomic(&config, TERMINAL_GIT_CONFIG.as_bytes())?;
            cmd.env("CPD_GIT_TOKEN", token);
            cmd.env("GIT_CONFIG_COUNT", "1");
            cmd.env("GIT_CONFIG_KEY_0", "include.path");
            cmd.env("GIT_CONFIG_VALUE_0", config.to_string_lossy().replace('\\', "/"));
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Không chạy được PowerShell: {}", e))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Không đọc được output terminal: {}", e))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("Không ghi được vào terminal: {}", e))?;
        let killer = child.clone_killer();
        let alive = Arc::new(AtomicBool::new(true));
        let reader_alive = alive.clone();

        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut exit_message: Option<String> = None;
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let data = base64::engine::general_purpose::STANDARD.encode(&buf[..n]);
                        if on_event.send(TerminalEvent::Data { data }).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        exit_message = Some(format!("Luồng đọc terminal kết thúc: {}", e));
                        break;
                    }
                }
            }
            reader_alive.store(false, Ordering::SeqCst);
            let _ = on_event.send(TerminalEvent::Exit {
                message: exit_message,
            });
        });

        let id = project_id.to_string();
        terminals.insert(
            id.clone(),
            TerminalHandle {
                master: pair.master,
                writer: Arc::new(Mutex::new(writer)),
                killer,
                alive,
            },
        );
        Ok(id)
    }

    pub fn terminal_write(&self, terminal_id: &str, data: &str) -> AppResult<()> {
        let writer = {
            let terminals = self
                .terminals
                .lock()
                .map_err(|_| "Bộ quản lý terminal bị khóa.".to_string())?;
            let handle = terminals
                .get(terminal_id)
                .ok_or_else(|| "Terminal không tồn tại hoặc đã đóng.".to_string())?;
            if !handle.alive.load(Ordering::SeqCst) {
                return Err("Tiến trình terminal đã kết thúc.".into());
            }
            handle.writer.clone()
        };
        let mut writer = writer
            .lock()
            .map_err(|_| "Bộ ghi terminal bị khóa.".to_string())?;
        writer
            .write_all(data.as_bytes())
            .map_err(|e| format!("Không ghi được vào terminal: {}", e))?;
        writer
            .flush()
            .map_err(|e| format!("Không đẩy được dữ liệu vào terminal: {}", e))?;
        Ok(())
    }

    pub fn terminal_resize(&self, terminal_id: &str, cols: u16, rows: u16) -> AppResult<()> {
        let terminals = self
            .terminals
            .lock()
            .map_err(|_| "Bộ quản lý terminal bị khóa.".to_string())?;
        let handle = terminals
            .get(terminal_id)
            .ok_or_else(|| "Terminal không tồn tại hoặc đã đóng.".to_string())?;
        handle
            .master
            .resize(pty_size(cols, rows))
            .map_err(|e| format!("Không đổi được kích thước terminal: {}", e))?;
        Ok(())
    }

    pub fn terminal_close(&self, terminal_id: &str) -> AppResult<()> {
        let mut terminals = self
            .terminals
            .lock()
            .map_err(|_| "Bộ quản lý terminal bị khóa.".to_string())?;
        if let Some(mut handle) = terminals.remove(terminal_id) {
            handle.shutdown();
        }
        Ok(())
    }

    /// Terminal đang đứng trong thư mục dự án sẽ khóa nó, cần tắt trước khi di chuyển.
    pub fn stop_project_terminal(&self, project_id: &str) {
        if let Ok(mut terminals) = self.terminals.lock() {
            if let Some(mut old) = terminals.remove(project_id) {
                old.shutdown();
            }
        }
    }

    pub fn close_all_terminals(&self) {
        if let Ok(mut terminals) = self.terminals.lock() {
            for (_, mut handle) in terminals.drain() {
                handle.shutdown();
            }
        }
    }
}
