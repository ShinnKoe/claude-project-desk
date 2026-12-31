import { dropDoc, isRaster, loadDoc, saveImage } from './imageDoc';
import { create } from 'zustand';
import * as api from './api';
import type {
  Bootstrap,
  ClaudeSyncResult,
  DownloadRecord,
  FileTree,
  GitDiff,
  GitStatus,
  GithubStore,
  PaneBounds,
  Profile,
  ProjectView,
  RepoInfo,
  ReviewPlan,
  Settings,
} from './types';
import { errorMessage, formatTime } from './utils';

export type ModalKind =
  | 'newProject'
  | 'adoptProject'
  | 'openProjectFile'
  | 'renameProject'
  | 'removeProject'
  | 'settings'
  | 'github'
  | 'history'
  | 'projectProfiles'
  | 'review'
  | null;

export interface ModalState {
  kind: ModalKind;
  projectId?: string;
  downloadId?: string;
}

export interface ConfirmState {
  title: string;
  message: string;
  confirmLabel: string;
  danger: boolean;
  onConfirm: () => void | Promise<void>;
}

export interface ToastState {
  id: number;
  kind: 'info' | 'success' | 'warn' | 'error';
  message: string;
}

export interface LogEntry {
  id: number;
  at: string;
  kind: 'info' | 'ok' | 'warn' | 'error';
  message: string;
}

export interface OpenTab {
  path: string;
  content: string;
  savedContent: string;
  hash: string | null;
  loading: boolean;
  error: string | null;
  stale: boolean;
}

export type ViewMode = 'code' | 'diff';

export interface ClaudeInfo {
  label: string | null;
  url: string | null;
  visible: boolean;
  error: string | null;
}

export interface RevealRequest {
  projectId: string;
  path: string;
  line: number;
  column: number;
  nonce: number;
}

export type PublishState =
  | { phase: 'idle' }
  | { phase: 'cloning'; repoName: string }
  | { phase: 'creating'; repoName: string }
  | { phase: 'pushing'; repoName: string }
  | { phase: 'done'; repoName: string; projectId: string }
  | { phase: 'failed'; repoName: string; projectId: string; detail: string }
  | { phase: 'noToken'; detail?: string };

export const MSG_NO_GITHUB_TOKEN = 'Chưa thiết lập token tài khoản GitHub';
export const MSG_CLONE_REPO = 'Clone repo về project';
export const MSG_DONE = 'Hoàn thành';
export const MSG_PUSH_FAILED = 'Thất bại, bấm để push lại';
export const msgPushing = (repoName: string) => `Đang push source lên repo ${repoName}`;

export function repoNameFromRemote(remoteUrl: string | null): string | null {
  if (!remoteUrl) return null;
  const cleaned = remoteUrl.trim().replace(/\/+$/, '').replace(/\.git$/i, '');
  if (!cleaned) return null;
  let name: string | undefined;
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(cleaned)) {
    try {
      const parts = new URL(cleaned).pathname.split('/').filter(Boolean);
      name = parts[parts.length - 1];
    } catch {
      name = undefined;
    }
  } else {
    const parts = cleaned.split(/[/:]/).filter(Boolean);
    name = parts[parts.length - 1];
  }
  return name || null;
}

/** Nhãn trạng thái publish chính xác theo yêu cầu (null = không hiển thị). */
export function publishStatusLabel(
  publishing: PublishState,
  activeProjectId: string | null,
): string | null {
  switch (publishing.phase) {
    case 'idle':
      return null;
    case 'cloning':
      return MSG_CLONE_REPO;
    case 'creating':
      return 'Đang tạo repository trên GitHub…';
    case 'pushing':
      return msgPushing(publishing.repoName);
    case 'done':
      return publishing.projectId === activeProjectId ? MSG_DONE : null;
    case 'failed':
      return publishing.projectId === activeProjectId ? MSG_PUSH_FAILED : null;
    case 'noToken':
      return MSG_NO_GITHUB_TOKEN;
  }
}

interface DeskState {
  ready: boolean;
  loadError: string | null;
  version: string;
  appDataDir: string;
  projects: ProjectView[];
  profiles: Profile[];
  settings: Settings;
  downloadsRootEffective: string;
  github: GithubStore;
  downloads: DownloadRecord[];
  activeProjectId: string | null;

  modal: ModalState | null;
  confirm: ConfirmState | null;
  toasts: ToastState[];
  logs: LogEntry[];

  showStudio: boolean;
  showClaude: boolean;
  studioRatio: number;
  bottomOpen: boolean;
  bottomHeight: number;
  bottomTab: 'terminal' | 'log' | 'build';
  buildLogs: string[];
  iconTick: number;
  buildInfo: Record<string, { start: number; end?: number; ok?: boolean }>;
  sidePanel: 'files' | 'search' | 'git';
  dropActive: boolean;
  buildRunning: string[];
  layoutPending: { id: string; name: string; path: string; ambiguous: boolean }[];

  treeByProject: Record<string, FileTree | null>;
  treeLoading: Record<string, boolean>;
  gitByProject: Record<string, GitStatus | null>;
  gitBusy: Record<string, boolean>;
  tabsByProject: Record<string, OpenTab[]>;
  activeFileByProject: Record<string, string | null>;
  viewModeByProject: Record<string, ViewMode>;
  gitDiffByProject: Record<string, GitDiff | null>;

  claude: ClaudeInfo;
  claudeSyncTick: number;
  claudeStuck: boolean;
  publishing: PublishState;
  reveal: RevealRequest | null;

  // --- core ---
  init: () => Promise<void>;
  refreshBootstrap: () => Promise<Bootstrap | null>;
  setActiveProject: (projectId: string) => Promise<void>;
  requestReveal: (projectId: string, path: string, line: number, column: number) => Promise<void>;
  clearReveal: () => void;
  bumpClaudeSync: () => void;

  // --- git publish pipeline ---
  runPushPipeline: (projectId: string, repoName: string, bindUrl: string | null) => Promise<void>;
  cloneRepo: (projectId: string, repoUrl: string, fullName: string) => Promise<boolean>;
  createRepoAndPush: (name: string, isPrivate: boolean, description: string) => Promise<void>;
  linkRemoteAndPush: (repoUrl: string, repoName: string) => Promise<void>;
  pushActive: () => Promise<void>;
  retryPush: () => Promise<void>;
  resetPublishState: () => void;

  // --- ui ---
  openModal: (modal: ModalState) => void;
  closeModal: () => void;
  askConfirm: (confirm: ConfirmState | null) => void;
  toast: (kind: ToastState['kind'], message: string) => void;
  dismissToast: (id: number) => void;
  log: (kind: LogEntry['kind'], message: string) => void;
  clearLogs: () => void;
  setShowStudio: (value: boolean) => void;
  setShowClaude: (value: boolean) => void;
  setStudioRatio: (ratio: number) => void;
  toggleBottom: (open?: boolean, tab?: 'terminal' | 'log' | 'build') => void;
  setBottomHeight: (h: number) => void;
  setBottomTab: (tab: 'terminal' | 'log' | 'build') => void;
  setSidePanel: (panel: 'files' | 'search' | 'git') => void;
  setDropActive: (value: boolean) => void;

  // --- studio ---
  refreshTree: (projectId?: string) => Promise<void>;
  refreshGit: (projectId?: string) => Promise<void>;
  openFile: (path: string) => Promise<void>;
  setActiveFile: (path: string) => void;
  closeTab: (path: string) => void;
  closeTabNow: (path: string) => void;
  updateTab: (path: string, content: string) => void;
  saveTab: (path: string, force?: boolean) => Promise<void>;
  reloadTab: (path: string, silent?: boolean) => Promise<void>;
  setViewMode: (mode: ViewMode) => void;
  openGitDiff: (path: string) => Promise<void>;
  closeGitDiff: () => void;
  refreshActiveFile: () => void;

  // --- downloads / claude ---
  refreshDownloads: () => Promise<void>;
  handleDownloadReady: (record: DownloadRecord) => void;
  handleDownloadFailed: (projectId: string | null, error: string) => void;
  refreshClaudeStatus: () => void;
  applyClaudeSyncResult: (result: ClaudeSyncResult) => void;
  setClaudeError: (message: string | null) => void;
}

let toastSeq = 0;
let logSeq = 0;

const MAX_LOGS = 3000;

function sortProjects(projects: ProjectView[]): ProjectView[] {
  return [...projects].sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
    return a.name.localeCompare(b.name, 'vi', { sensitivity: 'base' });
  });
}

function defaultTabFor(projectId: string): string | null {
  return null;
}

export const useDesk = create<DeskState>((set, get) => ({
  ready: false,
  loadError: null,
  version: '',
  appDataDir: '',
  projects: [],
  profiles: [],
  settings: { downloads_root: null },
  downloadsRootEffective: '',
  github: { accounts: [], active_account_id: null },
  downloads: [],
  activeProjectId: null,

  modal: null,
  confirm: null,
  toasts: [],
  logs: [],

  showStudio: true,
  showClaude: true,
  studioRatio: 0.655,
  bottomOpen: true,
  bottomHeight: 144,
  bottomTab: 'terminal',
  buildLogs: [],
  iconTick: 0,
  buildInfo: {},
  sidePanel: 'files',
  dropActive: false,
  buildRunning: [],
  layoutPending: [],

  treeByProject: {},
  treeLoading: {},
  gitByProject: {},
  gitBusy: {},
  tabsByProject: {},
  activeFileByProject: {},
  viewModeByProject: {},
  gitDiffByProject: {},

  claude: { label: null, url: null, visible: false, error: null },
  claudeSyncTick: 0,
  claudeStuck: false,
  publishing: { phase: 'idle' },
  reveal: null,

  init: async () => {
    try {
      const b = await api.apiBootstrap();
      const active =
        b.active_project_id && b.projects.some((p) => p.id === b.active_project_id)
          ? b.active_project_id
          : b.projects[0]?.id ?? null;
      set({
        ready: true,
        loadError: null,
        version: b.version,
        appDataDir: b.app_data_dir,
        projects: sortProjects(b.projects),
        profiles: b.profiles,
        settings: b.settings,
        downloadsRootEffective: b.downloads_root_effective,
        github: b.github,
        downloads: b.downloads,
        activeProjectId: b.settings.open_last_project ? active : null,
        showClaude: b.settings.auto_open_claude !== false,
      });
      get().log('ok', `Claude Project Desk v${b.version} đã sẵn sàng.`);
      if (active && b.settings.open_last_project) {
        void get().refreshTree(active);
        void get().refreshGit(active);
      }
    } catch (error) {
      set({ ready: true, loadError: errorMessage(error) });
    }
  },

  refreshBootstrap: async () => {
    try {
      const b = await api.apiBootstrap();
      const state = get();
      let active = state.activeProjectId;
      // Đang ở trang chủ và không có dự án mới thì ở lại trang chủ.
      const stayHome =
        !active && !b.settings.open_last_project && b.projects.every((p) => state.projects.some((o) => o.id === p.id));
      if (!stayHome && (!active || !b.projects.some((p) => p.id === active))) {
        active =
          b.active_project_id && b.projects.some((p) => p.id === b.active_project_id)
            ? b.active_project_id
            : b.projects[0]?.id ?? null;
      }
      set({
        version: b.version,
        appDataDir: b.app_data_dir,
        projects: sortProjects(b.projects),
        profiles: b.profiles,
        settings: b.settings,
        downloadsRootEffective: b.downloads_root_effective,
        github: b.github,
        downloads: b.downloads,
        activeProjectId: active,
      });
      return b;
    } catch (error) {
      get().toast('error', errorMessage(error));
      return null;
    }
  },

  setActiveProject: async (projectId) => {
    const state = get();
    if (state.activeProjectId === projectId) return;
    const project = state.projects.find((p) => p.id === projectId);
    if (!project) return;
    get().log('info', `Đổi dự án: đang gửi “${project.name}”…`);
    try {
      await api.apiSetActiveProject(projectId);
    } catch (error) {
      get().log('error', `Đổi sang “${project.name}” thất bại: ${errorMessage(error)}`);
      get().toast('error', errorMessage(error));
      return;
    }
    const busy =
      state.publishing.phase === 'cloning' ||
      state.publishing.phase === 'creating' ||
      state.publishing.phase === 'pushing';
    set({
      activeProjectId: projectId,
      publishing: busy ? state.publishing : { phase: 'idle' },
    });
    get().log('info', `Mở dự án “${project.name}”.`);
    if (!get().treeByProject[projectId]) void get().refreshTree(projectId);
    void get().refreshGit(projectId);
  },

  requestReveal: async (projectId, path, line, column) => {
    await get().openFile(path);
    set({ reveal: { projectId, path, line, column, nonce: Date.now() } });
  },
  clearReveal: () => set({ reveal: null }),
  bumpClaudeSync: () => set((s) => ({ claudeSyncTick: s.claudeSyncTick + 1 })),

  cloneRepo: async (projectId, repoUrl, fullName) => {
    const phase = get().publishing.phase;
    if (phase === 'cloning' || phase === 'creating' || phase === 'pushing') {
      get().toast('info', 'Một thao tác Git/GitHub khác đang chạy. Vui lòng đợi.');
      return false;
    }
    const display = fullName || repoUrl;
    set({ publishing: { phase: 'cloning', repoName: display } });
    get().log('info', `${MSG_CLONE_REPO}: ${display}…`);
    try {
      await api.apiGitClone(projectId, repoUrl);
      set({ publishing: { phase: 'done', repoName: display, projectId } });
      get().log('ok', `${MSG_CLONE_REPO} — ${MSG_DONE}: ${display}.`);
      get().toast('success', `Đã clone ${display} về project.`);
      await get().refreshGit(projectId);
      await get().refreshTree(projectId);
      if (get().activeProjectId === projectId) get().refreshActiveFile();
      return true;
    } catch (error) {
      set({ publishing: { phase: 'idle' } });
      const message = errorMessage(error);
      get().log('error', `${MSG_CLONE_REPO} thất bại: ${message}`);
      get().toast('error', message);
      return false;
    }
  },

  createRepoAndPush: async (name, isPrivate, description) => {
    const state = get();
    const projectId = state.activeProjectId;
    if (!projectId) return;
    const phase = state.publishing.phase;
    if (phase === 'cloning' || phase === 'creating' || phase === 'pushing') {
      get().toast('info', 'Một thao tác Git/GitHub khác đang chạy. Vui lòng đợi.');
      return;
    }
    if (!state.github.active_account_id) {
      set({ publishing: { phase: 'noToken' } });
      get().log('warn', MSG_NO_GITHUB_TOKEN);
      get().toast('warn', MSG_NO_GITHUB_TOKEN);
      return;
    }
    const trimmed = name.trim();
    set({ publishing: { phase: 'creating', repoName: trimmed } });
    get().log('info', `Đang tạo repository GitHub “${trimmed}”…`);
    let repo: RepoInfo;
    try {
      repo = await api.apiGithubCreateRepo(trimmed, isPrivate, description.trim());
    } catch (error) {
      set({ publishing: { phase: 'idle' } });
      const message = errorMessage(error);
      get().log('error', `Tạo repo thất bại: ${message}`);
      get().toast('error', message);
      return;
    }
    get().log('ok', `Đã tạo repo ${repo.full_name} (${repo.private ? 'private' : 'public'}), nhánh mặc định ${repo.default_branch}.`);
    await get().runPushPipeline(projectId, repo.name, repo.clone_url);
  },

  linkRemoteAndPush: async (repoUrl, repoName) => {
    const projectId = get().activeProjectId;
    if (!projectId) return;
    await get().runPushPipeline(projectId, repoName, repoUrl);
  },

  pushActive: async () => {
    const state = get();
    const projectId = state.activeProjectId;
    if (!projectId) return;
    const project = state.projects.find((p) => p.id === projectId);
    let status = state.gitByProject[projectId] ?? null;
    try {
      status = await api.apiGitStatus(projectId);
    } catch {
      // giữ trạng thái cũ
    }
    if (!status?.is_repo) {
      get().toast('warn', 'Dự án chưa phải repository Git. Hãy khởi tạo Git hoặc tạo repo GitHub trước.');
      return;
    }
    if (!status.has_remote) {
      get().toast('warn', 'Chưa có remote “origin”. Hãy tạo repo GitHub hoặc liên kết repo trước khi push.');
      return;
    }
    if (!get().github.active_account_id) {
      set({ publishing: { phase: 'noToken' } });
      get().log('warn', MSG_NO_GITHUB_TOKEN);
      get().toast('warn', MSG_NO_GITHUB_TOKEN);
      return;
    }
    const repoName = repoNameFromRemote(status.remote_url) ?? project?.name ?? 'origin';
    await get().runPushPipeline(projectId, repoName, null);
  },

  retryPush: async () => {
    const publishing = get().publishing;
    if (publishing.phase !== 'failed') return;
    await get().runPushPipeline(publishing.projectId, publishing.repoName, null);
  },

  resetPublishState: () => set({ publishing: { phase: 'idle' } }),

  runPushPipeline: async (projectId, repoName, bindUrl) => {
    set({ publishing: { phase: 'pushing', repoName } });
    get().log('info', msgPushing(repoName));
    try {
      if (!get().github.active_account_id) {
        set({ publishing: { phase: 'noToken' } });
        get().log('warn', MSG_NO_GITHUB_TOKEN);
        get().toast('warn', MSG_NO_GITHUB_TOKEN);
        return;
      }
      let status = await api.apiGitStatus(projectId);
      if (!status.is_repo) {
        await api.apiGitInit(projectId);
      }
      if (bindUrl) {
        await api.apiGitBindRemote(projectId, bindUrl);
      }
      status = await api.apiGitStatus(projectId);
      if (!status.is_repo) {
        throw new Error('Không khởi tạo được repository Git cho dự án.');
      }
      const noCommits = !status.head_exists;
      const hasChanges = status.files.length > 0;
      if (noCommits || hasChanges) {
        try {
          await api.apiGitCommit(
            projectId,
            noCommits
              ? 'Initial commit — Claude Project Desk'
              : 'Cập nhật từ Claude Project Desk',
            true,
          );
        } catch (error) {
          const message = errorMessage(error);
          if (!message.includes('Không có thay đổi nào đã stage')) throw error;
        }
      }
      const pushed = await api.apiGitPush(projectId);
      if (pushed.output.startsWith('Hai bên cùng sửa')) {
        get().log('warn', pushed.output.split('\n')[0]);
        get().toast('warn', 'Có file sửa cả hai bên, đã lấy bản trên máy. Xem Nhật ký hoạt động.');
      }
      set({ publishing: { phase: 'done', repoName, projectId } });
      get().log('ok', `${msgPushing(repoName)} — ${MSG_DONE}.`);
      get().toast('success', `Đã push source lên repo ${repoName}.`);
    } catch (error) {
      const message = errorMessage(error);
      if (message === MSG_NO_GITHUB_TOKEN) {
        set({ publishing: { phase: 'noToken' } });
        get().log('warn', MSG_NO_GITHUB_TOKEN);
        get().toast('warn', MSG_NO_GITHUB_TOKEN);
      } else {
        set({ publishing: { phase: 'failed', repoName, projectId, detail: message } });
        get().log('error', `Push lên repo ${repoName} thất bại: ${message}`);
        get().toast('error', `${MSG_PUSH_FAILED}: ${message}`);
      }
    }
    await get().refreshGit(projectId);
    const pid = get().activeProjectId;
    if (pid) void get().refreshTree(pid);
    // Push có thể đã kéo code mới về: tải lại file đang mở.
    get().refreshActiveFile();
  },

  openModal: (modal) => set({ modal, confirm: null }),
  closeModal: () => set({ modal: null }),
  askConfirm: (confirm) => set({ confirm }),

  toast: (kind, message) => {
    const id = ++toastSeq;
    set((s) => ({ toasts: [...s.toasts.slice(-4), { id, kind, message }] }));
    window.setTimeout(() => get().dismissToast(id), kind === 'error' ? 9000 : 5500);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  log: (kind, message) => {
    const entry: LogEntry = {
      id: ++logSeq,
      at: new Date().toISOString(),
      kind,
      message,
    };
    set((s) => ({ logs: [...s.logs.slice(-(MAX_LOGS - 1)), entry] }));
  },
  clearLogs: () => set({ logs: [] }),

  setShowStudio: (value) => {
    set((s) => {
      if (!value && !s.showClaude) return { showStudio: true };
      return { showStudio: value };
    });
  },
  setShowClaude: (value) => {
    set((s) => {
      if (!value && !s.showStudio) return { showClaude: true };
      return { showClaude: value };
    });
  },
  setStudioRatio: (ratio) => set({ studioRatio: Math.min(0.78, Math.max(0.22, ratio)) }),
  toggleBottom: (open, tab) =>
    set((s) => ({
      bottomOpen: open ?? !s.bottomOpen,
      bottomTab: tab ?? s.bottomTab,
    })),
  setBottomHeight: (h) => set({ bottomHeight: Math.min(560, Math.max(140, h)) }),
  setBottomTab: (tab) => set({ bottomTab: tab }),
  setSidePanel: (panel) => set({ sidePanel: panel }),
  setDropActive: (value) => set({ dropActive: value }),

  refreshTree: async (projectId) => {
    const pid = projectId ?? get().activeProjectId;
    if (!pid) return;
    set((s) => ({ treeLoading: { ...s.treeLoading, [pid]: true } }));
    try {
      const tree = await api.apiListTree(pid);
      set((s) => ({
        treeByProject: { ...s.treeByProject, [pid]: tree },
        treeLoading: { ...s.treeLoading, [pid]: false },
      }));
    } catch (error) {
      set((s) => ({ treeLoading: { ...s.treeLoading, [pid]: false } }));
      get().toast('error', errorMessage(error));
    }
  },

  refreshGit: async (projectId) => {
    const pid = projectId ?? get().activeProjectId;
    if (!pid) return;
    try {
      const status = await api.apiGitStatus(pid);
      set((s) => ({ gitByProject: { ...s.gitByProject, [pid]: status } }));
    } catch (error) {
      // Không phải repo hoặc lỗi đọc trạng thái: hiển thị trạng thái rỗng, không làm phiền.
      set((s) => ({
        gitByProject: {
          ...s.gitByProject,
          [pid]: {
            is_repo: false,
            branch: null,
            detached: false,
            upstream: null,
            ahead: 0,
            behind: 0,
            has_remote: false,
            remote_url: null,
            remote_web_url: null,
            head_exists: false,
            files: [],
            conflicts: 0,
            summary: errorMessage(error),
          },
        },
      }));
    }
  },

  openFile: async (path) => {
    const state = get();
    const pid = state.activeProjectId;
    if (!pid) return;
    const tabs = state.tabsByProject[pid] ?? [];
    const existing = tabs.find((t) => t.path === path);
    if (existing) {
      set((s) => ({
        activeFileByProject: { ...s.activeFileByProject, [pid]: path },
        viewModeByProject: { ...s.viewModeByProject, [pid]: 'code' },
      }));
      return;
    }
    // Ảnh do ImageView tự đọc, không nạp như file chữ.
    if (isRaster(path)) {
      const imageTab: OpenTab = { path, content: '', savedContent: '', hash: null, loading: false, error: null, stale: false };
      set((s) => ({
        tabsByProject: { ...s.tabsByProject, [pid]: [...(s.tabsByProject[pid] ?? []), imageTab] },
        activeFileByProject: { ...s.activeFileByProject, [pid]: path },
        viewModeByProject: { ...s.viewModeByProject, [pid]: 'code' },
      }));
      return;
    }
    const loadingTab: OpenTab = {
      path,
      content: '',
      savedContent: '',
      hash: null,
      loading: true,
      error: null,
      stale: false,
    };
    set((s) => ({
      tabsByProject: { ...s.tabsByProject, [pid]: [...(s.tabsByProject[pid] ?? []), loadingTab] },
      activeFileByProject: { ...s.activeFileByProject, [pid]: path },
      viewModeByProject: { ...s.viewModeByProject, [pid]: 'code' },
    }));
    try {
      const file = await api.apiReadTextFile(pid, path);
      set((s) => ({
        tabsByProject: {
          ...s.tabsByProject,
          [pid]: (s.tabsByProject[pid] ?? []).map((t) =>
            t.path === path
              ? {
                  ...t,
                  content: file.content,
                  savedContent: file.content,
                  hash: file.hash,
                  loading: false,
                  error: null,
                  stale: false,
                }
              : t,
          ),
        },
      }));
    } catch (error) {
      const message = errorMessage(error);
      set((s) => ({
        tabsByProject: {
          ...s.tabsByProject,
          [pid]: (s.tabsByProject[pid] ?? []).map((t) =>
            t.path === path ? { ...t, loading: false, error: message } : t,
          ),
        },
      }));
      get().toast('error', message);
    }
  },

  setActiveFile: (path) => {
    const pid = get().activeProjectId;
    if (!pid) return;
    set((s) => ({
      activeFileByProject: { ...s.activeFileByProject, [pid]: path },
      viewModeByProject: { ...s.viewModeByProject, [pid]: 'code' },
    }));
  },

  closeTab: (path) => {
    const state = get();
    const pid = state.activeProjectId;
    if (!pid) return;
    const tab = (state.tabsByProject[pid] ?? []).find((t) => t.path === path);
    if (!tab) return;
    const dirty = !tab.loading && !tab.error && tab.content !== tab.savedContent;
    if (dirty) {
      state.askConfirm({
        title: 'Đóng tab chưa lưu?',
        message: `“${path}” có thay đổi chưa lưu. Đóng tab sẽ bỏ các thay đổi này.`,
        confirmLabel: 'Đóng, bỏ thay đổi',
        danger: true,
        onConfirm: () => get().closeTabNow(path),
      });
      return;
    }
    get().closeTabNow(path);
  },

  closeTabNow: (path) => {
    const pid = get().activeProjectId;
    if (!pid) return;
    set((s) => {
      const tabs = (s.tabsByProject[pid] ?? []).filter((t) => t.path !== path);
      const active = s.activeFileByProject[pid];
      let nextActive = active ?? null;
      if (active === path) {
        const preferred =
          tabs.find((t) => t.path === s.activeFileByProject[pid])?.path ??
          null;
        nextActive = preferred ?? (tabs.length ? tabs[tabs.length - 1].path : null);
      }
      return {
        tabsByProject: { ...s.tabsByProject, [pid]: tabs },
        activeFileByProject: { ...s.activeFileByProject, [pid]: nextActive },
      };
    });
  },

  updateTab: (path, content) => {
    const pid = get().activeProjectId;
    if (!pid) return;
    set((s) => ({
      tabsByProject: {
        ...s.tabsByProject,
        [pid]: (s.tabsByProject[pid] ?? []).map((t) =>
          t.path === path ? { ...t, content, stale: t.stale } : t,
        ),
      },
    }));
  },

  saveTab: async (path, force = false) => {
    const state = get();
    const pid = state.activeProjectId;
    if (!pid) return;
    const tab = (state.tabsByProject[pid] ?? []).find((t) => t.path === path);
    if (!tab || tab.loading || tab.error) return;
    if (isRaster(path)) {
      await saveImage(pid, path);
      return;
    }
    try {
      const file = await api.apiSaveTextFile(pid, path, tab.content, force ? null : tab.hash);
      set((s) => ({
        tabsByProject: {
          ...s.tabsByProject,
          [pid]: (s.tabsByProject[pid] ?? []).map((t) =>
            t.path === path
              ? {
                  ...t,
                  content: file.content,
                  savedContent: file.content,
                  hash: file.hash,
                  stale: false,
                }
              : t,
          ),
        },
      }));
      get().log('ok', `Đã lưu ${path}.`);
      void get().refreshTree(pid);
      void get().refreshGit(pid);
    } catch (error) {
      const message = errorMessage(error);
      if (message.startsWith('CONFLICT:')) {
        set((s) => ({
          tabsByProject: {
            ...s.tabsByProject,
            [pid]: (s.tabsByProject[pid] ?? []).map((t) =>
              t.path === path ? { ...t, stale: true } : t,
            ),
          },
        }));
        get().toast('warn', 'File đã thay đổi bên ngoài kể từ lúc mở. Hãy chọn tải lại hoặc ghi đè.');
      } else {
        get().toast('error', message);
        get().log('error', `Lưu ${path} thất bại: ${message}`);
      }
    }
  },

  reloadTab: async (path, silent = false) => {
    const pid = get().activeProjectId;
    if (!pid) return;
    if (isRaster(path)) {
      dropDoc(pid, path);
      await loadDoc(pid, path).catch((error) => get().toast('error', errorMessage(error)));
      return;
    }
    try {
      const file = await api.apiReadTextFile(pid, path);
      set((s) => ({
        tabsByProject: {
          ...s.tabsByProject,
          [pid]: (s.tabsByProject[pid] ?? []).map((t) =>
            t.path === path
              ? {
                  ...t,
                  content: file.content,
                  savedContent: file.content,
                  hash: file.hash,
                  loading: false,
                  error: null,
                  stale: false,
                }
              : t,
          ),
        },
      }));
      if (!silent) get().toast('info', `Đã tải lại ${path} từ đĩa.`);
    } catch (error) {
      get().toast('error', errorMessage(error));
    }
  },

  setViewMode: (mode) => {
    const pid = get().activeProjectId;
    if (!pid) return;
    set((s) => ({ viewModeByProject: { ...s.viewModeByProject, [pid]: mode } }));
  },

  openGitDiff: async (path) => {
    const pid = get().activeProjectId;
    if (!pid) return;
    try {
      const diff = await api.apiGitFileDiff(pid, path);
      set((s) => ({
        gitDiffByProject: { ...s.gitDiffByProject, [pid]: diff },
        viewModeByProject: { ...s.viewModeByProject, [pid]: 'diff' },
      }));
    } catch (error) {
      get().toast('error', errorMessage(error));
    }
  },

  closeGitDiff: () => {
    const pid = get().activeProjectId;
    if (!pid) return;
    set((s) => ({
      gitDiffByProject: { ...s.gitDiffByProject, [pid]: null },
      viewModeByProject: { ...s.viewModeByProject, [pid]: 'code' },
    }));
  },

  refreshActiveFile: () => {
    const state = get();
    const pid = state.activeProjectId;
    if (!pid) return;
    const path = state.activeFileByProject[pid];
    if (!path) return;
    const tab = (state.tabsByProject[pid] ?? []).find((t) => t.path === path);
    if (tab && !tab.loading && !tab.error && tab.content === tab.savedContent) {
      void get().reloadTab(path, true);
    }
  },

  refreshDownloads: async () => {
    try {
      const downloads = await api.apiListDownloads(null);
      set({ downloads });
    } catch (error) {
      get().toast('error', errorMessage(error));
    }
  },

  handleDownloadReady: (record) => {
    void get().refreshDownloads();
    get().log('ok', `Đã tải xong “${record.original_name}” cho dự án “${record.project_name}”.`);
    get().toast('success', `Đã tải xong ${record.original_name}`);
    const modal = get().modal;
    if (!modal) {
      set({ modal: { kind: 'review', projectId: record.project_id, downloadId: record.id } });
    } else {
      get().toast('info', 'File tải xong đang chờ trong Lịch sử áp dụng để xem lại & áp dụng.');
    }
  },

  handleDownloadFailed: (projectId, error) => {
    void get().refreshDownloads();
    get().log('error', `Tải xuống thất bại${projectId ? ` (dự án ${projectId})` : ''}: ${error}`);
    get().toast('error', `Tải xuống thất bại: ${error}`);
  },

  refreshClaudeStatus: () => {
    const state = get();
    const project = state.projects.find((p) => p.id === state.activeProjectId) ?? null;
    const profileId = project?.active_profile_id ?? null;
    const profile = state.profiles.find((p) => p.id === profileId) ?? null;
    const linked = project?.profiles.find((p) => p.id === profileId) ?? null;
    set((s) => ({
      claude: {
        ...s.claude,
        url: linked?.chat_url ?? null,
      },
    }));
  },

  applyClaudeSyncResult: (result) => {
    set((s) => ({
      claude: {
        label: result.label,
        url: result.url ?? null,
        visible: result.visible,
        error: null,
      },
    }));
  },

  setClaudeError: (message) => {
    set((s) => ({
      claude: {
        ...s.claude,
        visible: false,
        error: message,
      },
    }));
  },
}));

// ---------------------------------------------------------------------------
// Selectors (thuần, không tạo object mới mỗi lần gọi)
// ---------------------------------------------------------------------------

export function selectActiveProject(state: DeskState): ProjectView | null {
  return state.projects.find((p) => p.id === state.activeProjectId) ?? null;
}

export function selectActiveProfile(state: DeskState): Profile | null {
  const project = selectActiveProject(state);
  if (!project?.active_profile_id) return null;
  return state.profiles.find((p) => p.id === project.active_profile_id) ?? null;
}

const EMPTY_TABS: OpenTab[] = [];

export function selectActiveTabs(state: DeskState): OpenTab[] {
  return state.activeProjectId ? state.tabsByProject[state.activeProjectId] ?? EMPTY_TABS : EMPTY_TABS;
}

export function selectActiveTab(state: DeskState): OpenTab | null {
  const pid = state.activeProjectId;
  if (!pid) return null;
  const path = state.activeFileByProject[pid];
  if (!path) return null;
  return (state.tabsByProject[pid] ?? []).find((t) => t.path === path) ?? null;
}

export function selectActiveViewMode(state: DeskState): ViewMode {
  return state.activeProjectId ? state.viewModeByProject[state.activeProjectId] ?? 'code' : 'code';
}

export function selectActiveGit(state: DeskState): GitStatus | null {
  return state.activeProjectId ? state.gitByProject[state.activeProjectId] ?? null : null;
}

export function selectActiveDiff(state: DeskState): GitDiff | null {
  return state.activeProjectId ? state.gitDiffByProject[state.activeProjectId] ?? null : null;
}

// Zustand v5 dùng useSyncExternalStore: selector phải trả về tham chiếu ổn định.
// Cache theo tham chiếu mảng downloads để không tạo mảng mới ở mỗi lần đọc snapshot.
let pendingDownloadsSource: DownloadRecord[] | null = null;
let pendingDownloadsCache: DownloadRecord[] = [];

export function selectPendingDownloads(state: DeskState): DownloadRecord[] {
  if (state.downloads === pendingDownloadsSource) return pendingDownloadsCache;
  pendingDownloadsSource = state.downloads;
  pendingDownloadsCache = state.downloads.filter((d) => d.status === 'completed' && !d.applied_at);
  return pendingDownloadsCache;
}

export { formatTime, defaultTabFor };
