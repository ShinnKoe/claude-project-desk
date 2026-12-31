import { invoke, Channel } from '@tauri-apps/api/core';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { writeText as clipboardWriteText } from '@tauri-apps/plugin-clipboard-manager';
import type {
  ApplyResult,
  Baseline,
  Bootstrap,
  ClaudeSyncResult,
  DeleteProfileResult,
  DownloadRecord,
  FileTree,
  GitActionResult,
  GitBranch,
  GitCommitResult,
  GitDiff,
  GitStatus,
  GithubStore,
  PaneBounds,
  Profile,
  ProjectView,
  RepoInfo,
  ReviewDecision,
  ReviewPlan,
  ReviewPreview,
  SearchMatch,
  Settings,
  TerminalEvent,
  TextFile,
  UndoResult,
} from './types';

// ---------------------------------------------------------------------------
// Project + profiles + settings
// ---------------------------------------------------------------------------

export const apiBootstrap = () => invoke<Bootstrap>('bootstrap');

export const apiCreateProject = (name: string, parentDir: string, profileId: string | null) =>
  invoke<ProjectView>('create_project', { name, parentDir, profileId });

export const apiAdoptProject = (name: string, folderPath: string, profileId: string | null) =>
  invoke<ProjectView>('adopt_project', { name, folderPath, profileId });

export const apiOpenProjectFile = (filePath: string) =>
  invoke<ProjectView>('open_project_file', { filePath });

export const apiRenameProject = (projectId: string, newName: string) =>
  invoke<ProjectView>('rename_project', { projectId, newName });

export const apiSetProjectPinned = (projectId: string, pinned: boolean) =>
  invoke<ProjectView>('set_project_pinned', { projectId, pinned });

export const apiRemoveProject = (projectId: string, deleteSource: boolean, confirmName: string | null) =>
  invoke<void>('remove_project', { projectId, deleteSource, confirmName });

export const apiSetActiveProject = (projectId: string) =>
  invoke<void>('set_active_project', { projectId });

export const apiSetProjectActiveProfile = (projectId: string, profileId: string) =>
  invoke<ProjectView>('set_project_active_profile', { projectId, profileId });

export const apiLinkProjectProfile = (projectId: string, profileId: string) =>
  invoke<ProjectView>('link_project_profile', { projectId, profileId });

export const apiUnlinkProjectProfile = (projectId: string, profileId: string) =>
  invoke<ProjectView>('unlink_project_profile', { projectId, profileId });

export const apiCreateProfile = (name: string) => invoke<Profile>('create_profile', { name });

export const apiRenameProfile = (profileId: string, newName: string) =>
  invoke<Profile>('rename_profile', { profileId, newName });

export const apiDeleteProfile = (profileId: string) =>
  invoke<DeleteProfileResult>('delete_profile', { profileId });

export const apiSetDownloadsRoot = (path: string | null) =>
  invoke<Settings>('set_downloads_root', { path });

// ---------------------------------------------------------------------------
// Studio
// ---------------------------------------------------------------------------

export const apiListTree = (projectId: string) => invoke<FileTree>('list_tree', { projectId });

export const apiReadTextFile = (projectId: string, path: string) =>
  invoke<TextFile>('read_text_file', { projectId, path });

export const apiSaveTextFile = (
  projectId: string,
  path: string,
  content: string,
  expectedHash: string | null,
) => invoke<TextFile>('save_text_file', { projectId, path, content, expectedHash });

export const apiCreateEntry = (projectId: string, path: string, isDir: boolean) =>
  invoke<void>('create_entry', { projectId, path, isDir });

export const apiSearchProject = (projectId: string, query: string, caseSensitive: boolean) =>
  invoke<SearchMatch[]>('search_project', { projectId, query, caseSensitive });

export const apiMarkSent = (projectId: string, paths: string[] | null) =>
  invoke<Baseline>('mark_sent', { projectId, paths });

// ---------------------------------------------------------------------------
// Git + GitHub
// ---------------------------------------------------------------------------

export const apiGitStatus = (projectId: string) => invoke<GitStatus>('git_status', { projectId });
export const apiGitInit = (projectId: string) => invoke<GitActionResult>('git_init', { projectId });
export const apiGitClone = (projectId: string, repoUrl: string) =>
  invoke<GitActionResult>('git_clone', { projectId, repoUrl });
export const apiGitBindRemote = (projectId: string, repoUrl: string) =>
  invoke<GitActionResult>('git_bind_remote', { projectId, repoUrl });
export const apiGitCreateBranch = (projectId: string, name: string) =>
  invoke<GitActionResult>('git_create_branch', { projectId, name });
export const apiGitCheckoutBranch = (projectId: string, name: string) =>
  invoke<GitActionResult>('git_checkout_branch', { projectId, name });
export const apiGitBranches = (projectId: string) => invoke<GitBranch[]>('git_branches', { projectId });
export const apiGitCommit = (projectId: string, message: string, stageAll: boolean) =>
  invoke<GitCommitResult>('git_commit', { projectId, message, stageAll });
export const apiGitPull = (projectId: string) => invoke<GitActionResult>('git_pull', { projectId });
export const apiGitPush = (projectId: string) => invoke<GitActionResult>('git_push', { projectId });
export const apiGitFileDiff = (projectId: string, path: string) =>
  invoke<GitDiff>('git_file_diff', { projectId, path });

export const apiGithubAddAccount = (token: string) =>
  invoke<GithubStore>('github_add_account', { token });
export const apiGithubFetchIdentity = (accountId: string) =>
  invoke<[string, string]>('github_fetch_identity', { accountId });
export const apiGithubSetIdentity = (accountId: string, name: string, email: string) =>
  invoke('github_set_identity', { accountId, name, email });
export const apiGithubRemoveAccount = (accountId: string) =>
  invoke<GithubStore>('github_remove_account', { accountId });
export const apiGithubSetActiveAccount = (accountId: string) =>
  invoke<GithubStore>('github_set_active_account', { accountId });
export const apiGithubListRepos = () => invoke<RepoInfo[]>('github_list_repos');
export const apiGithubCreateRepo = (name: string, isPrivate: boolean, description: string) =>
  invoke<RepoInfo>('github_create_repo', { name, private: isPrivate, description });

// ---------------------------------------------------------------------------
// Downloads + review
// ---------------------------------------------------------------------------

export const apiListDownloads = (projectId: string | null) =>
  invoke<DownloadRecord[]>('list_downloads', { projectId });

export const apiInspectDownload = (projectId: string, downloadId: string, keepRoot: boolean | null = null) =>
  invoke<ReviewPlan>('inspect_download', { projectId, downloadId, keepRoot });
export const apiDiscardDownload = (projectId: string, downloadId: string) =>
  invoke<void>('discard_download', { projectId, downloadId });

export const apiPreviewReviewItem = (
  projectId: string,
  downloadId: string,
  itemId: string,
  target: string | null,
) => invoke<ReviewPreview>('preview_review_item', { projectId, downloadId, itemId, target });

export const apiApplyReview = (projectId: string, downloadId: string, decisions: ReviewDecision[]) =>
  invoke<ApplyResult>('apply_review', { projectId, downloadId, decisions });

export const apiUndoApply = (projectId: string, backupId: string, force: boolean) =>
  invoke<UndoResult>('undo_apply', { projectId, backupId, force });

export const apiStageDroppedFiles = (projectId: string, paths: string[]) =>
  invoke<DownloadRecord[]>('stage_dropped_files', { projectId, paths });

// ---------------------------------------------------------------------------
// Claude window + terminal
// ---------------------------------------------------------------------------

export const apiClaudeSync = (
  projectId: string | null,
  profileId: string | null,
  bounds: PaneBounds | null,
  visible: boolean,
) => invoke<ClaudeSyncResult>('claude_sync', { projectId, profileId, bounds, visible });

export const apiClaudeOpenUrl = (url: string) =>
  invoke<ClaudeSyncResult>('claude_open_url', { url });

export const apiLayoutPending = () =>
  invoke<{ id: string; name: string; path: string; ambiguous: boolean }[]>('layout_pending');
export const apiLayoutMigrate = (projectId: string, moveFiles: boolean) =>
  invoke<void>('layout_migrate', { projectId, moveFiles });
export const apiClaudeSetOpacity = (alpha: number) => invoke<void>('claude_set_opacity', { alpha });
export const apiClaudeReset = () => invoke<void>('claude_reset');
export const apiClaudePinChat = () => invoke<string>('claude_pin_chat');
export const apiClaudeReload = () => invoke<void>('claude_reload');

export function apiTerminalStart(
  projectId: string,
  cols: number,
  rows: number,
  onEvent: (event: TerminalEvent) => void,
): Promise<string> {
  const channel = new Channel<TerminalEvent>();
  channel.onmessage = onEvent;
  return invoke<string>('terminal_start', { projectId, cols, rows, onEvent: channel });
}

export const apiTerminalWrite = (terminalId: string, data: string) =>
  invoke<void>('terminal_write', { terminalId, data });

export const apiTerminalResize = (terminalId: string, cols: number, rows: number) =>
  invoke<void>('terminal_resize', { terminalId, cols, rows });

export const apiTerminalClose = (terminalId: string) =>
  invoke<void>('terminal_close', { terminalId });

// ---------------------------------------------------------------------------
// Dialog + clipboard helpers
// ---------------------------------------------------------------------------

export async function pickFolder(title: string): Promise<string | null> {
  const result = await openDialog({ directory: true, multiple: false, title });
  if (!result) return null;
  return Array.isArray(result) ? result[0] ?? null : result;
}

export async function pickProjectFile(title: string): Promise<string | null> {
  const result = await openDialog({
    directory: false,
    multiple: false,
    title,
    filters: [{ name: 'Claude Project Desk (*.claude-project.json)', extensions: ['json'] }],
  });
  if (!result) return null;
  return Array.isArray(result) ? result[0] ?? null : result;
}

export async function copyToClipboard(text: string): Promise<void> {
  await clipboardWriteText(text);
}
