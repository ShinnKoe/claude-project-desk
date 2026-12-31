use crate::state::{read_project_file, AppState, DownloadStatus};
use crate::util::{ensure_dir, now_compact, AppResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::MutexGuard;
use tauri::webview::DownloadEvent;
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, PhysicalPosition, PhysicalSize, State, Url,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

pub const CLAUDE_WINDOW_PREFIX: &str = "claude-";
pub const CLAUDE_NEW_CHAT_URL: &str = "https://claude.ai/new";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PaneBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug)]
pub struct ClaudeWindowInfo {
    pub label: String,
    pub project_id: String,
    pub profile_id: String,
    pub url: String,
}

#[derive(Default)]
pub struct ClaudeState {
    pub info: Option<ClaudeWindowInfo>,
    pub bounds: Option<PaneBounds>,
    pub want_visible: bool,
    pub seq: u64,
    /// URL đang tải -> đường dẫn đích đã chốt (dự phòng khi Finished không trả về path).
    pub pending_downloads: HashMap<String, PathBuf>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClaudeSyncResult {
    pub label: Option<String>,
    pub project_id: Option<String>,
    pub profile_id: Option<String>,
    pub url: Option<String>,
    pub visible: bool,
    pub recreated: bool,
    pub navigated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClaudeNavigated {
    pub project_id: String,
    pub profile_id: String,
    pub url: String,
    /// Link chat chuẩn đã lưu (nếu URL hiện tại là /chat/<id>).
    pub chat_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DownloadFailed {
    pub project_id: Option<String>,
    pub download_id: Option<String>,
    pub error: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DownloadChanged {
    pub project_id: Option<String>,
    pub download_id: Option<String>,
    pub status: String,
}

/// Gửi sự kiện chỉ tới webview của cửa sổ chính — không bao giờ eval gì vào trang Claude.
pub fn emit_main<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    let _ = app.emit_to(EventTarget::webview("main"), event, payload);
}

pub fn is_claude_host(url: &Url) -> bool {
    match url.host_str() {
        Some(host) => {
            let host = host.to_lowercase();
            host == "claude.ai" || host.ends_with(".claude.ai")
        }
        None => false,
    }
}

/// Nếu URL là một cuộc trò chuyện Claude hợp lệ, trả về link chuẩn để lưu.
pub fn chat_url_from_claude_url(url: &Url) -> Option<String> {
    if url.scheme() != "https" || !is_claude_host(url) {
        return None;
    }
    let mut segments = url.path_segments()?;
    let first = segments.next()?.to_lowercase();
    if first != "chat" {
        return None;
    }
    let id = segments.next()?;
    // Chỉ nhận id dạng UUID của Claude: 8-4-4-4-12 ký tự hex.
    if !is_chat_id(id) {
        return None;
    }
    Some(format!("https://claude.ai/chat/{}", id))
}

fn is_chat_id(id: &str) -> bool {
    id.len() == 36
        && id.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

pub fn validate_claude_url(raw: &str) -> AppResult<Url> {
    let parsed = Url::parse(raw.trim()).map_err(|e| format!("Link Claude không hợp lệ: {}", e))?;
    if parsed.scheme() != "https" || !is_claude_host(&parsed) {
        return Err("Chỉ mở được link https://claude.ai/... trong khung Claude.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Link Claude không được chứa thông tin đăng nhập.".into());
    }
    Ok(parsed)
}

/// Giao diện nhận ra chuỗi này để thử lại.
const CLAUDE_BUSY: &str = "CLAUDE_BUSY";

fn lock_claude(state: &AppState) -> AppResult<MutexGuard<'_, ClaudeState>> {
    state
        .claude
        .lock()
        .map_err(|_| "Trạng thái cửa sổ Claude bị khóa ngoài ý muốn.".to_string())
}

fn apply_bounds(main: &WebviewWindow, claude: &WebviewWindow, bounds: &PaneBounds) -> AppResult<()> {
    if !bounds.x.is_finite() || !bounds.y.is_finite() || !bounds.width.is_finite() || !bounds.height.is_finite() {
        return Err("Tọa độ khung Claude không hợp lệ.".into());
    }
    let scale = main
        .scale_factor()
        .map_err(|e| format!("Không lấy được tỉ lệ màn hình: {}", e))?;
    let origin = main
        .inner_position()
        .map_err(|e| format!("Không lấy được vị trí cửa sổ chính: {}", e))?;
    let x = origin.x + (bounds.x.clamp(0.0, 20000.0) * scale).round() as i32;
    let y = origin.y + (bounds.y.clamp(0.0, 20000.0) * scale).round() as i32;
    let width = ((bounds.width.clamp(40.0, 20000.0)) * scale).round() as u32;
    let height = ((bounds.height.clamp(40.0, 20000.0)) * scale).round() as u32;
    claude
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| format!("Không đặt được vị trí cửa sổ Claude: {}", e))?;
    claude
        .set_size(PhysicalSize::new(width, height))
        .map_err(|e| format!("Không đặt được kích thước cửa sổ Claude: {}", e))?;
    Ok(())
}

/// Được gọi khi cửa sổ chính di chuyển/resize/đổi DPI để cửa sổ Claude bám theo khung.
pub fn reposition_claude(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let snapshot = {
        let Ok(claude) = state.claude.lock() else {
            return;
        };
        claude.info.as_ref().map(|info| {
            (
                info.label.clone(),
                claude.bounds.clone(),
                claude.want_visible,
            )
        })
    };
    let Some((label, Some(bounds), want_visible)) = snapshot else {
        return;
    };
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    let Some(claude) = app.get_webview_window(&label) else {
        return;
    };
    let _ = apply_bounds(&main, &claude, &bounds);
    if !want_visible {
        let _ = claude.hide();
    }
}

fn destroy_claude_window(app: &AppHandle, claude: &mut ClaudeState) {
    if let Some(info) = claude.info.take() {
        if let Some(window) = app.get_webview_window(&info.label) {
            let _ = window.destroy();
        }
    }
    claude.pending_downloads.clear();
}

/// Lưu link chat (nếu là /chat/<id>) cho đúng dự án và báo về cửa sổ chính.
fn record_claude_url(app: &AppHandle, label: &str, url: &Url) {
    let state = app.state::<AppState>();
    let current = {
        let Ok(claude) = state.claude.lock() else {
            return;
        };
        claude
            .info
            .as_ref()
            .filter(|info| info.label == label)
            .map(|info| (info.project_id.clone(), info.profile_id.clone()))
    };
    let Some((project_id, profile_id)) = current else {
        return;
    };
    // Chỉ lưu lần đầu; chat gốc đã có thì giữ nguyên (đổi bằng nút ghim).
    let saved = chat_url_from_claude_url(url)
        .and_then(|chat| state.remember_chat_url(&project_id, &profile_id, &chat).ok())
        .and_then(|pref| pref.chat_url);
    emit_main(
        app,
        "claude://navigated",
        ClaudeNavigated {
            project_id,
            profile_id,
            url: url.to_string(),
            chat_url: saved,
        },
    );
}

/// claude.ai đổi URL bằng History API (không tải lại trang) nên on_navigation không được gọi.
/// Đọc URL của webview mỗi giây (chỉ đọc, không chèn script); dừng khi cửa sổ bị thay/đóng.
fn watch_claude_url(app: AppHandle, label: String) {
    std::thread::spawn(move || {
        let mut last: Option<Url> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let Some(window) = app.get_webview_window(&label) else {
                break;
            };
            let Ok(url) = window.url() else {
                continue;
            };
            if last.as_ref() != Some(&url) {
                record_claude_url(&app, &label, &url);
                last = Some(url);
            }
        }
    });
}

/// Tạo cửa sổ Claude thuộc sở hữu cửa sổ chính, neo đúng vào khung bên phải.
fn build_claude_window(
    app: &AppHandle,
    state: &AppState,
    label: &str,
    profile_id: &str,
    target: &Url,
    bounds: &PaneBounds,
) -> AppResult<WebviewWindow> {
    let main = app
        .get_webview_window("main")
        .ok_or_else(|| "Không tìm thấy cửa sổ chính.".to_string())?;
    let data_dir = {
        let inner = state.lock_inner()?;
        let profile = inner
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| "Profile trình duyệt không tồn tại.".to_string())?;
        PathBuf::from(&profile.data_dir)
    };
    ensure_dir(&data_dir)?;

    // Kích thước/tọa độ ban đầu (sẽ được đặt chính xác ngay sau khi tạo).
    let scale = main.scale_factor().unwrap_or(1.0);
    let width = ((bounds.width.clamp(40.0, 20000.0)) * scale).round() as u32;
    let height = ((bounds.height.clamp(40.0, 20000.0)) * scale).round() as u32;

    let dl_app = app.clone();
    let dl_label = label.to_string();
    let nav_app = app.clone();
    let nav_label = label.to_string();

    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(target.clone()))
        .title("Claude")
        .parent(&main)
        .map_err(|e| format!("Không neo được cửa sổ Claude vào cửa sổ chính: {}", e))?
        .inner_size(bounds.width.max(40.0), bounds.height.max(40.0))
        .position(bounds.x.max(0.0), bounds.y.max(0.0))
        .decorations(false)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .disable_drag_drop_handler()
        .data_directory(data_dir)
        .on_navigation(move |url| {
            let scheme = url.scheme();
            if scheme != "https" && scheme != "http" {
                return false;
            }
            record_claude_url(&nav_app, &nav_label, url);
            true
        })
        .on_download(move |_webview, event| {
            handle_download(&dl_app, &dl_label, event)
        });

    let window = builder
        .build()
        .map_err(|e| format!("Không tạo được cửa sổ Claude: {}", e))?;
    // Đặt lại kích thước vật lý chính xác theo tỉ lệ màn hình của cửa sổ chính.
    let _ = window.set_size(PhysicalSize::new(width.max(80), height.max(80)));
    watch_claude_url(app.clone(), label.to_string());
    Ok(window)
}

fn handle_download(app: &AppHandle, label: &str, event: DownloadEvent<'_>) -> bool {
    let state = app.state::<AppState>();
    match event {
        DownloadEvent::Requested { url, destination } => {
            let project_id = {
                let Ok(claude) = state.claude.lock() else {
                    return false;
                };
                claude
                    .info
                    .as_ref()
                    .filter(|info| info.label == label)
                    .map(|info| info.project_id.clone())
            };
            let Some(project_id) = project_id else {
                return false;
            };
            let timestamp = now_compact();
            let suggested = destination
                .file_name()
                .map(|n| n.to_string_lossy().into_owned());
            match state.plan_download(&project_id, &url, suggested.as_deref(), &timestamp) {
                Ok((dest, record)) => {
                    *destination = dest.clone();
                    if let Ok(mut claude) = state.claude.lock() {
                        claude.pending_downloads.insert(url.to_string(), dest);
                    }
                    emit_main(
                        app,
                        "downloads://changed",
                        DownloadChanged {
                            project_id: Some(project_id),
                            download_id: Some(record.id),
                            status: "pending".into(),
                        },
                    );
                    true
                }
                Err(error) => {
                    emit_main(
                        app,
                        "downloads://failed",
                        DownloadFailed {
                            project_id: Some(project_id),
                            download_id: None,
                            error,
                        },
                    );
                    false
                }
            }
        }
        DownloadEvent::Finished { url, path, success } => {
            let mapped_path = path.clone().or_else(|| {
                state
                    .claude
                    .lock()
                    .ok()
                    .and_then(|claude| claude.pending_downloads.get(url.as_str()).cloned())
            });
            let result = match mapped_path {
                Some(path) => state.finish_download(&path, success),
                None => state.finish_download_by_url(url.as_str(), success),
            };
            if let Ok(mut claude) = state.claude.lock() {
                claude.pending_downloads.remove(url.as_str());
            }
            match result {
                Ok(Some(record)) => {
                    if record.status == DownloadStatus::Completed
                        && std::path::Path::new(&record.stored_path).is_file()
                    {
                        emit_main(app, "downloads://ready", record);
                    } else {
                        emit_main(
                            app,
                            "downloads://failed",
                            DownloadFailed {
                                project_id: Some(record.project_id.clone()),
                                download_id: Some(record.id.clone()),
                                error: if record.status == DownloadStatus::Failed {
                                    record
                                        .error
                                        .clone()
                                        .unwrap_or_else(|| "Tải xuống thất bại.".into())
                                } else {
                                    "Tải xuống báo hoàn tất nhưng file không tồn tại trên đĩa.".into()
                                },
                            },
                        );
                    }
                }
                Ok(None) => {
                    if !success {
                        emit_main(
                            app,
                            "downloads://failed",
                            DownloadFailed {
                                project_id: None,
                                download_id: None,
                                error: format!("Tải xuống thất bại: {}", url),
                            },
                        );
                    }
                }
                Err(error) => {
                    emit_main(
                        app,
                        "downloads://failed",
                        DownloadFailed {
                            project_id: None,
                            download_id: None,
                            error,
                        },
                    );
                }
            }
            true
        }
        _ => true,
    }
}

fn resolve_saved_chat_url(state: &AppState, project_id: &str, profile_id: &str) -> Option<String> {
    let file_path = state.project_file_path(project_id).ok()?;
    let file = read_project_file(&file_path).ok()?;
    file.profiles
        .iter()
        .find(|p| p.id == profile_id)
        .and_then(|p| p.chat_url.clone())
        .and_then(|raw| validate_claude_url(&raw).ok())
        .map(|url| url.to_string())
}

impl AppState {
    /// Đồng bộ cửa sổ Claude với dự án/profile đang chọn và khung hiển thị bên phải.
    pub fn claude_sync(
        &self,
        app: &AppHandle,
        project_id: Option<String>,
        profile_id: Option<String>,
        bounds: Option<PaneBounds>,
        visible: bool,
    ) -> AppResult<ClaudeSyncResult> {
        let op = self.claude_op_handle()?;
        let _op = op.try_lock().map_err(|_| CLAUDE_BUSY.to_string())?;
        let main = app
            .get_webview_window("main")
            .ok_or_else(|| "Không tìm thấy cửa sổ chính.".to_string())?;

        // Cửa sổ Claude chỉ tồn tại khi có đủ dự án + profile + khung hợp lệ.
        let project_id = project_id.filter(|id| !id.trim().is_empty());
        let profile_id = profile_id.filter(|id| !id.trim().is_empty());
        let valid_bounds = bounds.as_ref().filter(|b| {
            b.x.is_finite()
                && b.y.is_finite()
                && b.width.is_finite()
                && b.height.is_finite()
                && b.width >= 40.0
                && b.height >= 40.0
                && b.x >= 0.0
                && b.y >= 0.0
        }).cloned();

        if let Some(b) = bounds.as_ref() {
            if let Ok(mut claude) = self.claude.lock() {
                if b.x.is_finite() && b.y.is_finite() && b.width.is_finite() && b.height.is_finite() {
                    claude.bounds = Some(b.clone());
                } else {
                    claude.bounds = None;
                }
            }
        }

        if project_id.is_none() || profile_id.is_none() || valid_bounds.is_none() {
            let mut claude = lock_claude(self)?;
            destroy_claude_window(app, &mut claude);
            claude.want_visible = false;
            return Ok(ClaudeSyncResult {
                label: None,
                project_id: None,
                profile_id: None,
                url: None,
                visible: false,
                recreated: false,
                navigated: false,
            });
        }
        let project_id = project_id.unwrap();
        let profile_id = profile_id.unwrap();
        let bounds = valid_bounds.unwrap();

        // Xác thực profile tồn tại và lấy data dir.
        {
            let inner = self.lock_inner()?;
            if !inner.profiles.iter().any(|p| p.id == profile_id) {
                return Err("Profile trình duyệt không tồn tại. Hãy tạo hoặc chọn profile khác.".into());
            }
        }
        let _ctx = self.project_context(&project_id)?;

        let target_url = resolve_saved_chat_url(self, &project_id, &profile_id)
            .unwrap_or_else(|| CLAUDE_NEW_CHAT_URL.to_string());
        let target = Url::parse(&target_url)
            .map_err(|e| format!("Link chat đã lưu không hợp lệ: {}", e))?;

        let mut recreated = false;
        let mut navigated = false;
        let final_label: Option<String>;

        // Kiểm tra cửa sổ hiện tại còn sống không.
        {
            let mut claude = lock_claude(self)?;
            if let Some(info) = claude.info.clone() {
                if app.get_webview_window(&info.label).is_none() {
                    claude.info = None;
                }
            }
        }

        // Trường hợp 1: cửa sổ hiện tại dùng đúng profile -> tái sử dụng.
        let reuse = {
            let claude = lock_claude(self)?;
            match &claude.info {
                Some(info) if info.profile_id == profile_id => Some(info.clone()),
                _ => None,
            }
        };
        if let Some(info) = reuse {
            final_label = Some(info.label.clone());
            if info.project_id != project_id {
                // Đổi dự án trong cùng profile: điều hướng tới chat đã lưu của dự án mới.
                {
                    let mut claude = lock_claude(self)?;
                    if let Some(current) = claude.info.as_mut() {
                        current.project_id = project_id.clone();
                        current.url = target_url.clone();
                    }
                }
                if let Some(window) = app.get_webview_window(&info.label) {
                    window
                        .navigate(target)
                        .map_err(|e| format!("Không mở được link Claude: {}", e))?;
                    navigated = true;
                }
            }
        } else {
            // Trường hợp 2: chưa có cửa sổ hoặc khác profile -> tạo mới (profile mới có data dir riêng).
            let (label, previous_exists) = {
                let mut claude = lock_claude(self)?;
                let previous_exists = claude.info.is_some();
                destroy_claude_window(app, &mut claude);
                claude.seq += 1;
                let label = format!("{}{}", CLAUDE_WINDOW_PREFIX, claude.seq);
                // Đặt thông tin trước khi build để on_navigation/on_download nhận đúng dự án.
                claude.info = Some(ClaudeWindowInfo {
                    label: label.clone(),
                    project_id: project_id.clone(),
                    profile_id: profile_id.clone(),
                    url: target_url.clone(),
                });
                (label, previous_exists)
            };
            let _ = previous_exists;
            match build_claude_window(app, self, &label, &profile_id, &target, &bounds) {
                Ok(_window) => {
                    recreated = true;
                    final_label = Some(label);
                }
                Err(e) => {
                    let mut claude = lock_claude(self)?;
                    if claude.info.as_ref().map(|i| i.label == label).unwrap_or(false) {
                        claude.info = None;
                    }
                    return Err(e);
                }
            }
        }

        let want_visible = visible;
        let label = final_label.ok_or_else(|| "Không tạo được cửa sổ Claude.".to_string())?;
        let window = app
            .get_webview_window(&label)
            .ok_or_else(|| "Cửa sổ Claude vừa tạo không còn tồn tại.".to_string())?;
        apply_bounds(&main, &window, &bounds)?;
        {
            let mut claude = lock_claude(self)?;
            claude.want_visible = want_visible;
        }
        if want_visible {
            let already_visible = window.is_visible().unwrap_or(false);
            if !already_visible {
                window
                    .show()
                    .map_err(|e| format!("Không hiển thị được cửa sổ Claude: {}", e))?;
            }
        } else if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        }

        Ok(ClaudeSyncResult {
            label: Some(label),
            project_id: Some(project_id),
            profile_id: Some(profile_id),
            url: Some(target_url),
            visible: want_visible,
            recreated,
            navigated,
        })
    }

    pub fn claude_open_url(&self, app: &AppHandle, url: &str) -> AppResult<ClaudeSyncResult> {
        let parsed = validate_claude_url(url)?;
        let op = self.claude_op_handle()?;
        let _op = op.try_lock().map_err(|_| CLAUDE_BUSY.to_string())?;
        let (label, window) = {
            let claude = lock_claude(self)?;
            let info = claude
                .info
                .clone()
                .ok_or_else(|| "Khung Claude chưa được mở cho dự án này.".to_string())?;
            (info.label.clone(), info)
        };
        let window_handle = app
            .get_webview_window(&label)
            .ok_or_else(|| "Cửa sổ Claude không còn tồn tại.".to_string())?;
        {
            let mut claude = lock_claude(self)?;
            if let Some(info) = claude.info.as_mut() {
                if info.label == label {
                    info.url = parsed.to_string();
                }
            }
        }
        let _ = window;
        window_handle
            .navigate(parsed.clone())
            .map_err(|e| format!("Không mở được link Claude: {}", e))?;
        // Lưu link chat nếu người dùng mở một chat cụ thể.
        if let Some(chat_url) = chat_url_from_claude_url(&parsed) {
            let info = { lock_claude(self)?.info.clone() };
            if let Some(info) = info {
                let _ = self.remember_chat_url(&info.project_id, &info.profile_id, &chat_url);
            }
        }
        let claude = lock_claude(self)?;
        Ok(ClaudeSyncResult {
            label: Some(label),
            project_id: claude.info.as_ref().map(|i| i.project_id.clone()),
            profile_id: claude.info.as_ref().map(|i| i.profile_id.clone()),
            url: Some(parsed.to_string()),
            visible: claude.want_visible,
            recreated: false,
            navigated: true,
        })
    }

    /// Người dùng bấm nút ghim: đặt chat đang mở làm chat gốc (ghi đè id cũ).
    pub fn claude_pin_chat(&self, app: &AppHandle) -> AppResult<String> {
        let op = self.claude_op_handle()?;
        let _op = op.try_lock().map_err(|_| CLAUDE_BUSY.to_string())?;
        let info = lock_claude(self)?
            .info
            .clone()
            .ok_or_else(|| "Khung Claude chưa được mở cho dự án này.".to_string())?;
        let url = app
            .get_webview_window(&info.label)
            .ok_or_else(|| "Cửa sổ Claude không còn tồn tại.".to_string())?
            .url()
            .map_err(|e| format!("Không đọc được link Claude: {}", e))?;
        let chat = chat_url_from_claude_url(&url).ok_or_else(|| {
            "Chưa có id chat (đang ở claude.ai/new hoặc không phải đoạn chat). Hãy gửi một tin nhắn rồi bấm lại.".to_string()
        })?;
        self.set_chat_url(&info.project_id, &info.profile_id, &chat)?;
        Ok(chat)
    }

    /// Đóng cửa sổ Claude (dùng khi thoát ứng dụng hoặc dọn trạng thái).
    pub fn shutdown_claude(&self, app: &AppHandle) {
        if let Ok(mut claude) = self.claude.lock() {
            destroy_claude_window(app, &mut claude);
            claude.want_visible = false;
        }
    }

    fn claude_op_handle(&self) -> AppResult<std::sync::Arc<std::sync::Mutex<()>>> {
        Ok(self.claude_op.lock().map_err(|_| "Khóa cửa sổ Claude bị hỏng.".to_string())?.clone())
    }

    /// Cứu khi một lệnh bị kẹt: bỏ khóa cũ, hủy cửa sổ; lần đồng bộ sau sẽ tạo lại.
    pub fn claude_reset(&self, app: &AppHandle) -> AppResult<()> {
        *self.claude_op.lock().map_err(|_| "Khóa cửa sổ Claude bị hỏng.".to_string())? = Default::default();
        let mut claude = lock_claude(self)?;
        destroy_claude_window(app, &mut claude);
        Ok(())
    }

    pub fn claude_reload(&self, app: &AppHandle) -> AppResult<()> {
        let label = {
            let claude = lock_claude(self)?;
            claude
                .info
                .as_ref()
                .map(|i| i.label.clone())
                .ok_or_else(|| "Khung Claude chưa được mở.".to_string())?
        };
        let window = app
            .get_webview_window(&label)
            .ok_or_else(|| "Cửa sổ Claude không còn tồn tại.".to_string())?;
        window
            .reload()
            .map_err(|e| format!("Không tải lại được khung Claude: {}", e))
    }
}

/// Gọi thẳng user32 để chỉnh độ trong suốt cả cửa sổ WebView2 (không cần thêm thư viện).
#[cfg(windows)]
fn set_window_alpha(hwnd: isize, alpha: u8) {
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        fn SetLayeredWindowAttributes(hwnd: isize, key: u32, alpha: u8, flags: u32) -> i32;
    }
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_LAYERED: isize = 0x0008_0000;
    const LWA_ALPHA: u32 = 2;
    // SAFETY: hwnd lấy từ cửa sổ đang tồn tại của chính app.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if style & WS_EX_LAYERED == 0 {
            if alpha == 255 {
                return;
            }
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED);
        }
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        // Đã rõ hẳn thì gỡ chế độ trong suốt để WebView2 vẽ bình thường.
        if alpha == 255 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & !WS_EX_LAYERED);
        }
    }
}

impl AppState {
    pub fn claude_set_opacity(&self, app: &AppHandle, alpha: u8) -> AppResult<()> {
        let label = lock_claude(self)?.info.as_ref().map(|info| info.label.clone());
        #[cfg(windows)]
        if let Some(window) = label.and_then(|l| app.get_webview_window(&l)) {
            let hwnd = window.hwnd().map_err(|e| e.to_string())?;
            set_window_alpha(hwnd.0 as isize, alpha);
        }
        #[cfg(not(windows))]
        let _ = (app, label, alpha);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(raw: &str) -> Url {
        Url::parse(raw).unwrap()
    }

    #[test]
    fn chat_urls_are_recognized_and_normalized() {
        assert_eq!(
            chat_url_from_claude_url(&url("https://claude.ai/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d")).as_deref(),
            Some("https://claude.ai/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d")
        );
        assert_eq!(
            chat_url_from_claude_url(&url("https://claude.ai/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d?foo=1#frag")).as_deref(),
            Some("https://claude.ai/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d")
        );
        assert_eq!(
            chat_url_from_claude_url(&url("https://claude.ai/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d/")).as_deref(),
            Some("https://claude.ai/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d")
        );
        assert_eq!(chat_url_from_claude_url(&url("https://claude.ai/new")), None);
        assert_eq!(chat_url_from_claude_url(&url("https://claude.ai/chat/new")), None);
        assert_eq!(chat_url_from_claude_url(&url("https://claude.ai/chat/")), None);
        assert_eq!(chat_url_from_claude_url(&url("https://claude.ai/login")), None);
        assert_eq!(
            chat_url_from_claude_url(&url("https://evil.example/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d")),
            None
        );
        assert_eq!(
            chat_url_from_claude_url(&url("http://claude.ai/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d")),
            None
        );
        assert_eq!(
            chat_url_from_claude_url(&url("https://claude.ai/chat/bad id")),
            None
        );
    }

    #[test]
    fn claude_host_detection() {
        assert!(is_claude_host(&url("https://claude.ai/")));
        assert!(is_claude_host(&url("https://api.claude.ai/")));
        assert!(!is_claude_host(&url("https://claude.ai.evil.com/")));
        assert!(!is_claude_host(&url("https://notclaude.ai/")));
        assert!(!is_claude_host(&url("https://claude.ai@evil.com/")));
    }

    #[test]
    fn validate_claude_url_rejects_foreign_or_credentials() {
        let ok = validate_claude_url("https://claude.ai/chat/1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d").unwrap();
        assert_eq!(ok.scheme(), "https");
        for bad in [
            "http://claude.ai/chat/abc",
            "https://evil.com/chat/abc",
            "https://claude.ai.evil.com/chat/abc",
            "javascript:alert(1)",
            "https://user:pass@claude.ai/chat/abc",
            "file:///C:/secret",
        ] {
            assert!(validate_claude_url(bad).is_err(), "phải từ chối {bad}");
        }
    }
}
