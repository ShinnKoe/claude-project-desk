export interface ProjectProfileRef {
  id: string;
  name: string;
  chat_url: string | null;
}

export interface ProjectView {
  id: string;
  name: string;
  description: string;
  source_root: string;
  pinned: boolean;
  created_at: string;
  updated_at: string;
  profiles: ProjectProfileRef[];
  file_path: string;
  source_path: string;
  active_profile_id: string | null;
}

export interface Profile {
  id: string;
  name: string;
  data_dir: string;
  created_at: string;
}

export interface Settings {
  downloads_root: string | null;
  open_last_project?: boolean;
  auto_open_claude?: boolean | null;
  projects_folder?: string | null;
}

export interface GithubAccount {
  id: string;
  login: string;
  name: string | null;
  avatar_url: string | null;
  github_id: number;
  created_at: string;
  commit_name?: string | null;
  commit_email?: string | null;
}

export interface GithubStore {
  accounts: GithubAccount[];
  active_account_id: string | null;
}

export type DownloadKind = 'download' | 'dropped' | 'picked';
export type DownloadStatus = 'pending' | 'completed' | 'failed';

export interface DownloadRecord {
  id: string;
  project_id: string;
  project_name: string;
  original_name: string;
  stored_path: string;
  size: number;
  kind: DownloadKind;
  status: DownloadStatus;
  error: string | null;
  created_at: string;
  completed_at: string | null;
  applied_at: string | null;
  last_backup_id: string | null;
}

export interface Bootstrap {
  projects: ProjectView[];
  profiles: Profile[];
  settings: Settings;
  downloads_root_effective: string;
  github: GithubStore;
  downloads: DownloadRecord[];
  active_project_id: string | null;
  version: string;
  app_data_dir: string;
}

export interface FileNode {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  children: FileNode[];
}

export interface FileTree {
  nodes: FileNode[];
  truncated: boolean;
}

export interface TextFile {
  path: string;
  content: string;
  size: number;
  modified_ms: number;
  hash: string;
  line_count: number;
}

export interface SearchMatch {
  path: string;
  line: number;
  column: number;
  preview: string;
}

export interface Baseline {
  project_id: string;
  updated_at: string;
  files: Record<string, string>;
}

export interface GitFileChange {
  path: string;
  orig_path: string | null;
  index_status: string;
  worktree_status: string;
  staged: boolean;
  unstaged: boolean;
  untracked: boolean;
  conflicted: boolean;
}

export interface GitStatus {
  is_repo: boolean;
  branch: string | null;
  detached: boolean;
  upstream: string | null;
  ahead: number;
  behind: number;
  has_remote: boolean;
  remote_url: string | null;
  remote_web_url: string | null;
  head_exists: boolean;
  files: GitFileChange[];
  conflicts: number;
  summary: string;
}

export interface GitActionResult {
  output: string;
  status: GitStatus;
}

export interface GitCommitResult {
  commit: string;
  output: string;
  status: GitStatus;
}

export interface GitBranch {
  name: string;
  current: boolean;
  upstream: string | null;
}

export interface GitDiff {
  path: string;
  original: string;
  modified: string;
  binary: boolean;
  existed_in_head: boolean;
  exists_in_worktree: boolean;
  note: string | null;
}

export interface RepoInfo {
  id: number;
  name: string;
  full_name: string;
  owner: string;
  private: boolean;
  clone_url: string;
  html_url: string;
  default_branch: string;
  description: string | null;
  updated_at: string | null;
}

export type ReviewStatus = 'added' | 'modified' | 'unchanged' | 'needs_target' | 'blocked';

export interface ReviewItem {
  id: string;
  source_name: string;
  target: string | null;
  status: ReviewStatus;
  candidates: string[];
  selected: boolean;
  changed_since_sent: boolean;
  note: string | null;
  size: number;
}

export interface ReviewPlan {
  download_id: string;
  project_id: string;
  project_name: string;
  archive: boolean;
  archive_name: string;
  root_folder?: string | null;
  keep_root?: boolean;
  stripped_root: string | null;
  items: ReviewItem[];
  baseline_updated_at: string | null;
  skipped_entries: string[];
}

export interface ReviewPreview {
  item_id: string;
  target: string | null;
  resolved_status: ReviewStatus | null;
  changed_since_sent: boolean;
  original: string | null;
  modified: string | null;
  binary: boolean;
  message: string | null;
  error: string | null;
}

export interface ReviewDecision {
  item_id: string;
  selected: boolean;
  target: string | null;
}

export interface AppliedFile {
  path: string;
  action: string;
  changed_since_sent: boolean;
  backup_existed: boolean;
}

export interface ApplyResult {
  backup_id: string;
  applied: AppliedFile[];
  skipped: number;
  applied_at: string;
}

export interface UndoResult {
  backup_id: string;
  restored: string[];
  removed: string[];
  undone_at: string;
}

export interface DeleteProfileResult {
  profile_id: string;
  data_removed: boolean;
  warning: string | null;
}

export interface PaneBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ClaudeSyncResult {
  label: string | null;
  project_id: string | null;
  profile_id: string | null;
  url: string | null;
  visible: boolean;
  recreated: boolean;
  navigated: boolean;
}

export interface ClaudeNavigatedEvent {
  project_id: string;
  profile_id: string;
  url: string;
  chat_url: string | null;
}

export interface DownloadFailedEvent {
  project_id: string | null;
  download_id: string | null;
  error: string;
}

export type TerminalEvent =
  | { type: 'data'; data: string }
  | { type: 'exit'; message: string | null };
