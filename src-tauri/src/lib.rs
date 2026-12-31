mod claude;
mod download;
mod fsops;
mod git;
mod buildrun;
mod layout;
mod release;
mod system;
mod tools;
mod github;
mod paths;
mod profiles;
mod project;
mod settings;
mod state;
mod terminal;
mod util;

use claude::{ClaudeSyncResult, PaneBounds};
use download::{ApplyResult, ReviewDecision, ReviewPlan, ReviewPreview, UndoResult};
use fsops::{FileTree, SearchMatch, TextFile};
use git::{GitActionResult, GitBranch, GitCommitResult, GitDiff, GitStatus};
use github::RepoInfo;
use profiles::DeleteProfileResult;
use serde::Serialize;
use state::{
    AppState, Baseline, Bootstrap, DownloadKind, DownloadRecord, GithubStore, Profile,
    ProjectView, Settings,
};
use tauri::{AppHandle, Manager, State, WindowEvent};
use terminal::TerminalEvent;

// ---------------------------------------------------------------------------
// Bootstrap + project commands
// ---------------------------------------------------------------------------

#[tauri::command(async)]
fn bootstrap(state: State<'_, AppState>) -> Result<Bootstrap, String> {
    state.bootstrap()
}

#[tauri::command(async)]
fn create_project(
    state: State<'_, AppState>,
    name: String,
    parent_dir: String,
    profile_id: Option<String>,
) -> Result<ProjectView, String> {
    state.create_project(&name, &parent_dir, profile_id.as_deref())
}

#[tauri::command(async)]
fn adopt_project(
    state: State<'_, AppState>,
    name: String,
    folder_path: String,
    profile_id: Option<String>,
) -> Result<ProjectView, String> {
    state.adopt_project(&name, &folder_path, profile_id.as_deref())
}

#[tauri::command(async)]
fn open_project_file(state: State<'_, AppState>, file_path: String) -> Result<ProjectView, String> {
    state.open_project_file(&file_path)
}

#[tauri::command(async)]
fn rename_project(
    state: State<'_, AppState>,
    project_id: String,
    new_name: String,
) -> Result<ProjectView, String> {
    state.rename_project(&project_id, &new_name)
}

#[tauri::command(async)]
fn set_project_pinned(
    state: State<'_, AppState>,
    project_id: String,
    pinned: bool,
) -> Result<ProjectView, String> {
    state.set_project_pinned(&project_id, pinned)
}

#[tauri::command(async)]
fn remove_project(
    state: State<'_, AppState>,
    project_id: String,
    delete_source: bool,
    confirm_name: Option<String>,
) -> Result<(), String> {
    state.remove_project(&project_id, delete_source, confirm_name.as_deref())
}

#[tauri::command(async)]
fn set_active_project(state: State<'_, AppState>, project_id: String) -> Result<(), String> {
    state.set_active_project(&project_id)
}

#[tauri::command(async)]
fn set_project_active_profile(
    state: State<'_, AppState>,
    project_id: String,
    profile_id: String,
) -> Result<ProjectView, String> {
    state.set_project_active_profile(&project_id, &profile_id)
}

#[tauri::command(async)]
fn link_project_profile(
    state: State<'_, AppState>,
    project_id: String,
    profile_id: String,
) -> Result<ProjectView, String> {
    state.link_project_profile(&project_id, &profile_id)
}

#[tauri::command(async)]
fn unlink_project_profile(
    state: State<'_, AppState>,
    project_id: String,
    profile_id: String,
) -> Result<ProjectView, String> {
    state.unlink_project_profile(&project_id, &profile_id)
}

// ---------------------------------------------------------------------------
// Profiles + settings
// ---------------------------------------------------------------------------

#[tauri::command(async)]
fn create_profile(state: State<'_, AppState>, name: String) -> Result<Profile, String> {
    state.create_profile(&name)
}

#[tauri::command(async)]
fn rename_profile(
    state: State<'_, AppState>,
    profile_id: String,
    new_name: String,
) -> Result<Profile, String> {
    state.rename_profile(&profile_id, &new_name)
}

#[tauri::command(async)]
fn delete_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<DeleteProfileResult, String> {
    state.delete_profile(&profile_id)
}

#[tauri::command(async)]
fn set_downloads_root(
    state: State<'_, AppState>,
    path: Option<String>,
) -> Result<Settings, String> {
    state.set_downloads_root(path)
}

// ---------------------------------------------------------------------------
// Studio: file tree, editor, search
// ---------------------------------------------------------------------------

#[tauri::command(async)]
fn list_tree(state: State<'_, AppState>, project_id: String) -> Result<FileTree, String> {
    state.list_tree(&project_id)
}

#[tauri::command(async)]
fn read_text_file(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<TextFile, String> {
    state.read_text_file(&project_id, &path)
}

#[tauri::command(async)]
fn save_text_file(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    content: String,
    expected_hash: Option<String>,
) -> Result<TextFile, String> {
    state.save_text_file(&project_id, &path, &content, expected_hash.as_deref())
}

#[tauri::command(async)]
fn create_entry(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    is_dir: bool,
) -> Result<(), String> {
    state.create_entry(&project_id, &path, is_dir)
}

#[tauri::command(async)]
fn search_project(
    state: State<'_, AppState>,
    project_id: String,
    query: String,
    case_sensitive: bool,
) -> Result<Vec<SearchMatch>, String> {
    state.search_project(&project_id, &query, case_sensitive)
}

#[tauri::command(async)]
fn mark_sent(
    state: State<'_, AppState>,
    project_id: String,
    paths: Option<Vec<String>>,
) -> Result<Baseline, String> {
    state.mark_sent(&project_id, paths)
}

// ---------------------------------------------------------------------------
// Git + GitHub
// ---------------------------------------------------------------------------

#[tauri::command(async)]
fn git_status(state: State<'_, AppState>, project_id: String) -> Result<GitStatus, String> {
    state.git_status(&project_id)
}

#[tauri::command(async)]
fn git_init(state: State<'_, AppState>, project_id: String) -> Result<GitActionResult, String> {
    state.git_init(&project_id)
}

#[tauri::command(async)]
fn git_clone(
    state: State<'_, AppState>,
    project_id: String,
    repo_url: String,
) -> Result<GitActionResult, String> {
    state.git_clone(&project_id, &repo_url)
}

#[tauri::command(async)]
fn git_bind_remote(
    state: State<'_, AppState>,
    project_id: String,
    repo_url: String,
) -> Result<GitActionResult, String> {
    state.git_bind_remote(&project_id, &repo_url)
}

#[tauri::command(async)]
fn git_create_branch(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> Result<GitActionResult, String> {
    state.git_create_branch(&project_id, &name)
}

#[tauri::command(async)]
fn git_checkout_branch(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> Result<GitActionResult, String> {
    state.git_checkout_branch(&project_id, &name)
}

#[tauri::command(async)]
fn git_branches(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<GitBranch>, String> {
    state.git_branches(&project_id)
}

#[tauri::command(async)]
fn git_commit(
    state: State<'_, AppState>,
    project_id: String,
    message: String,
    stage_all: bool,
) -> Result<GitCommitResult, String> {
    state.git_commit(&project_id, &message, stage_all)
}

#[tauri::command(async)]
fn git_pull(state: State<'_, AppState>, project_id: String) -> Result<GitActionResult, String> {
    state.git_pull(&project_id)
}

#[tauri::command(async)]
fn git_push(state: State<'_, AppState>, project_id: String) -> Result<GitActionResult, String> {
    state.git_push(&project_id)
}

#[tauri::command(async)]
fn git_push_mirror(state: State<'_, AppState>, project_id: String) -> Result<GitActionResult, String> {
    state.git_push_mirror(&project_id)
}

#[tauri::command(async)]
fn fs_move(state: State<'_, AppState>, project_id: String, from: String, to: String) -> Result<(), String> {
    state.fs_move(&project_id, &from, &to)
}

#[tauri::command(async)]
fn git_file_diff(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<GitDiff, String> {
    state.git_file_diff(&project_id, &path)
}

#[tauri::command(async)]
async fn github_add_account(
    state: State<'_, AppState>,
    token: String,
) -> Result<GithubStore, String> {
    state.github_add_account(&token).await
}

#[tauri::command(async)]
fn github_remove_account(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<GithubStore, String> {
    state.github_remove_account(&account_id)
}

#[tauri::command(async)]
fn github_set_active_account(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<GithubStore, String> {
    state.github_set_active_account(&account_id)
}

#[tauri::command(async)]
async fn github_list_repos(state: State<'_, AppState>) -> Result<Vec<RepoInfo>, String> {
    state.github_list_repos().await
}

#[tauri::command(async)]
async fn github_create_repo(
    state: State<'_, AppState>,
    name: String,
    private: bool,
    description: String,
) -> Result<RepoInfo, String> {
    state.github_create_repo(&name, private, &description).await
}

// ---------------------------------------------------------------------------
// Downloads + review/apply/undo
// ---------------------------------------------------------------------------

#[tauri::command(async)]
fn list_downloads(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> Result<Vec<DownloadRecord>, String> {
    state.list_downloads(project_id.as_deref())
}

#[tauri::command(async)]
fn inspect_download(
    state: State<'_, AppState>,
    project_id: String,
    download_id: String,
    keep_root: Option<bool>,
) -> Result<ReviewPlan, String> {
    state.inspect_download_with(&project_id, &download_id, keep_root)
}

#[tauri::command(async)]
fn discard_download(state: State<'_, AppState>, project_id: String, download_id: String) -> Result<(), String> {
    state.discard_download(&project_id, &download_id)
}

#[tauri::command(async)]
fn preview_review_item(
    state: State<'_, AppState>,
    project_id: String,
    download_id: String,
    item_id: String,
    target: Option<String>,
) -> Result<ReviewPreview, String> {
    state.preview_review_item(&project_id, &download_id, &item_id, target.as_deref())
}

#[tauri::command(async)]
fn apply_review(
    state: State<'_, AppState>,
    project_id: String,
    download_id: String,
    decisions: Vec<ReviewDecision>,
) -> Result<ApplyResult, String> {
    state.apply_review(&project_id, &download_id, decisions)
}

#[tauri::command(async)]
fn undo_apply(
    state: State<'_, AppState>,
    project_id: String,
    backup_id: String,
    force: bool,
) -> Result<UndoResult, String> {
    state.undo_apply(&project_id, &backup_id, force)
}

#[tauri::command(async)]
fn stage_dropped_files(
    state: State<'_, AppState>,
    project_id: String,
    paths: Vec<String>,
) -> Result<Vec<DownloadRecord>, String> {
    state.stage_external_files(&project_id, &paths, DownloadKind::Dropped)
}

// ---------------------------------------------------------------------------
// Claude window (separate owned WebView2 window docked to the right pane)
// ---------------------------------------------------------------------------

#[tauri::command(async)]
fn claude_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: Option<String>,
    profile_id: Option<String>,
    bounds: Option<PaneBounds>,
    visible: bool,
) -> Result<ClaudeSyncResult, String> {
    state.claude_sync(&app, project_id, profile_id, bounds, visible)
}

#[tauri::command]
async fn github_fetch_identity(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<(String, String), String> {
    state.github_fetch_identity(&account_id).await
}

#[tauri::command(async)]
fn github_set_identity(
    state: State<'_, AppState>,
    account_id: String,
    name: String,
    email: String,
) -> Result<GithubStore, String> {
    state.github_set_identity(&account_id, &name, &email)
}

#[tauri::command(async)]
fn build_start(app: AppHandle, state: State<'_, AppState>, project_id: String, file: String) -> Result<(), String> {
    state.build_start(app, &project_id, &file)
}

#[tauri::command(async)]
fn build_stop(state: State<'_, AppState>, project_id: String) {
    state.build_stop(&project_id)
}

#[tauri::command(async)]
fn copy_source(state: State<'_, AppState>, project_id: String) -> Result<String, String> {
    state.copy_source(&project_id)
}

#[tauri::command(async)]
fn source_file_action(state: State<'_, AppState>, project_id: String, path: String, action: String) -> Result<(), String> {
    state.source_file_action(&project_id, &path, &action)
}

#[tauri::command(async)]
fn build_clean(state: State<'_, AppState>, project_id: String) -> Result<(), String> {
    state.build_clean(&project_id)
}

#[tauri::command(async)]
fn copy_build_log(state: State<'_, AppState>, project_id: String) -> Result<String, String> {
    state.copy_build_log(&project_id)
}

#[tauri::command(async)]
fn open_build_logs(state: State<'_, AppState>, project_id: String) -> Result<(), String> {
    state.open_build_logs(&project_id)
}

#[tauri::command(async)]
fn fs_copy(state: State<'_, AppState>, project_id: String, path: String, folder: String) -> Result<String, String> {
    state.fs_copy(&project_id, &path, &folder)
}

#[tauri::command(async)]
fn set_system_settings(
    state: State<'_, AppState>,
    open_last_project: bool,
    auto_open_claude: bool,
    projects_folder: Option<String>,
) -> Result<state::Settings, String> {
    state.set_system_settings(open_last_project, auto_open_claude, projects_folder)
}

#[tauri::command(async)]
fn set_project_icon(state: State<'_, AppState>, project_id: String, image: String) -> Result<(), String> {
    state.set_project_icon(&project_id, &image)
}

#[tauri::command(async)]
fn get_project_icon(state: State<'_, AppState>, project_id: String) -> Result<Option<String>, String> {
    state.get_project_icon(&project_id)
}

#[tauri::command(async)]
fn list_icon_history(state: State<'_, AppState>, project_id: String) -> Result<Vec<(String, String)>, String> {
    state.list_icon_history(&project_id)
}

#[tauri::command(async)]
fn use_old_icon(state: State<'_, AppState>, project_id: String, name: String) -> Result<(), String> {
    state.use_old_icon(&project_id, &name)
}

#[tauri::command(async)]
fn delete_old_icon(state: State<'_, AppState>, project_id: String, name: String) -> Result<(), String> {
    state.delete_old_icon(&project_id, &name)
}

#[tauri::command(async)]
fn read_image(state: State<'_, AppState>, project_id: String, path: String) -> Result<String, String> {
    state.read_image(&project_id, &path)
}

#[tauri::command(async)]
fn write_image(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    data: String,
    overwrite: bool,
    remove: Option<String>,
) -> Result<(), String> {
    state.write_image(&project_id, &path, &data, overwrite, remove.as_deref())
}

#[tauri::command(async)]
fn release_list(state: State<'_, AppState>, project_id: String) -> Result<Vec<release::ReleaseFile>, String> {
    state.release_list(&project_id)
}

#[tauri::command(async)]
fn release_action(state: State<'_, AppState>, project_id: String, path: String, action: String) -> Result<(), String> {
    state.release_action(&project_id, &path, &action)
}

#[tauri::command(async)]
fn layout_pending(state: State<'_, AppState>) -> Result<Vec<layout::LayoutPending>, String> {
    state.layout_pending()
}

#[tauri::command(async)]
fn layout_migrate(state: State<'_, AppState>, project_id: String, move_files: bool) -> Result<(), String> {
    state.layout_migrate(&project_id, move_files)
}

#[tauri::command(async)]
fn claude_set_opacity(app: AppHandle, state: State<'_, AppState>, alpha: u8) -> Result<(), String> {
    state.claude_set_opacity(&app, alpha)
}

#[tauri::command(async)]
fn claude_pin_chat(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    state.claude_pin_chat(&app)
}

#[tauri::command(async)]
fn claude_reset(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.claude_reset(&app)
}

#[tauri::command(async)]
fn claude_open_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<ClaudeSyncResult, String> {
    state.claude_open_url(&app, &url)
}

#[tauri::command(async)]
fn claude_reload(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.claude_reload(&app)
}

// ---------------------------------------------------------------------------
// Embedded terminal (ConPTY + PowerShell + xterm.js)
// ---------------------------------------------------------------------------

#[tauri::command(async)]
fn terminal_start(
    state: State<'_, AppState>,
    project_id: String,
    cols: u16,
    rows: u16,
    on_event: tauri::ipc::Channel<TerminalEvent>,
) -> Result<String, String> {
    state.terminal_start(&project_id, cols, rows, on_event)
}

#[tauri::command(async)]
fn terminal_write(
    state: State<'_, AppState>,
    terminal_id: String,
    data: String,
) -> Result<(), String> {
    state.terminal_write(&terminal_id, &data)
}

#[tauri::command(async)]
fn terminal_resize(
    state: State<'_, AppState>,
    terminal_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    state.terminal_resize(&terminal_id, cols, rows)
}

#[tauri::command(async)]
fn terminal_close(state: State<'_, AppState>, terminal_id: String) -> Result<(), String> {
    state.terminal_close(&terminal_id)
}

// ---------------------------------------------------------------------------
// App entry
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
struct AppInfo {
    version: String,
    app_data_dir: String,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            if let Ok(dir) = app.path().resource_dir() {
                util::use_bundled_git(&dir);
            }
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| -> Box<dyn std::error::Error> { format!("Không lấy được thư mục dữ liệu ứng dụng: {}", e).into() })?;
            let state = AppState::load(&data_dir)
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            app.manage(state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let app = window.app_handle();
            match event {
                WindowEvent::Moved(_) | WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    claude::reposition_claude(app);
                }
                WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                    if let Some(state) = app.try_state::<AppState>() {
                        state.close_all_terminals();
                        state.shutdown_claude(app);
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            create_project,
            adopt_project,
            open_project_file,
            rename_project,
            set_project_pinned,
            remove_project,
            set_active_project,
            set_project_active_profile,
            link_project_profile,
            unlink_project_profile,
            create_profile,
            rename_profile,
            delete_profile,
            set_downloads_root,
            list_tree,
            read_text_file,
            save_text_file,
            create_entry,
            search_project,
            mark_sent,
            git_status,
            git_init,
            git_clone,
            git_bind_remote,
            git_create_branch,
            git_checkout_branch,
            git_branches,
            git_commit,
            git_pull,
            git_push,
            git_push_mirror,
            fs_move,
            git_file_diff,
            github_add_account,
            github_fetch_identity,
            github_set_identity,
            github_remove_account,
            github_set_active_account,
            github_list_repos,
            github_create_repo,
            list_downloads,
            inspect_download,
            discard_download,
            preview_review_item,
            apply_review,
            undo_apply,
            stage_dropped_files,
            claude_sync,
            claude_open_url,
            claude_reset,
            claude_pin_chat,
            claude_set_opacity,
            build_start,
            build_stop,
            copy_source,
            source_file_action,
            build_clean,
            copy_build_log,
            open_build_logs,
            fs_copy,
            set_system_settings,
            set_project_icon,
            get_project_icon,
            list_icon_history,
            use_old_icon,
            delete_old_icon,
            read_image,
            write_image,
            release_list,
            release_action,
            layout_pending,
            layout_migrate,
            claude_reload,
            terminal_start,
            terminal_write,
            terminal_resize,
            terminal_close
        ])
        .run(tauri::generate_context!())
        .expect("Lỗi khi chạy Claude Project Desk");
}
