import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { FolderInput, RefreshCw } from 'lucide-react';
import * as api from './api';
import logo from './assets/logo-64.png';
import { ClaudePane } from './components/ClaudePane';
import { ProjectRail } from './components/ProjectRail';
import { StatusBar } from './components/StatusBar';
import { StudioPane } from './components/StudioPane';
import { Toasts } from './components/Toasts';
import { TopBar } from './components/TopBar';
import { ConfirmDialog } from './modals/ConfirmDialog';
import { GithubModal } from './modals/GithubModal';
import { HistoryModal } from './modals/HistoryModal';
import { ProjectProfilesModal } from './modals/ProjectProfilesModal';
import {
  AdoptProjectModal,
  NewProjectModal,
  OpenProjectFileModal,
  RemoveProjectModal,
  RenameProjectModal,
} from './modals/ProjectModals';
import { LayoutMigration } from './components/LayoutMigration';
import { HomeScreen } from './components/HomeScreen';
import { saveAll } from './saveAll';
import { ReviewModal } from './modals/ReviewModal';
import { SettingsModal } from './modals/SettingsModal';
import { selectActiveProject, useDesk } from './store';
import type {
  ClaudeNavigatedEvent,
  DownloadFailedEvent,
  DownloadRecord,
  PaneBounds,
} from './types';
import { Spinner } from './components/Modal';
import { errorMessage, cx } from './utils';

const MIN_PANE_SIDE = 0.2;
const MIN_PANE_SIDE_PX = 320;

/** Cập nhật link chat đã lưu khi Claude điều hướng trong cửa sổ WebView2 (sự kiện từ backend). */
function applyClaudeNavigated(payload: ClaudeNavigatedEvent): void {
  const store = useDesk.getState();
  const saved = payload.chat_url ?? null;
  if (saved) {
    useDesk.setState((s) => ({
      projects: s.projects.map((project) =>
        project.id !== payload.project_id
          ? project
          : {
              ...project,
              profiles: project.profiles.map((ref) =>
                ref.id === payload.profile_id ? { ...ref, chat_url: saved } : ref,
              ),
            },
      ),
    }));
  }
  const active = selectActiveProject(useDesk.getState());
  if (
    active &&
    active.id === payload.project_id &&
    active.active_profile_id === payload.profile_id
  ) {
    useDesk.setState((s) => ({
      claude: { ...s.claude, url: payload.url },
    }));
  }
}

const PANE_MS = 240;

/** Giữ khung lại thêm một nhịp sau khi ẩn để kịp chạy hiệu ứng. */
function usePresence(show: boolean) {
  const [mounted, setMounted] = useState(show);
  useEffect(() => {
    if (show) {
      setMounted(true);
      return;
    }
    const timer = window.setTimeout(() => setMounted(false), PANE_MS);
    return () => window.clearTimeout(timer);
  }, [show]);
  return { render: show || mounted, closing: !show && mounted };
}

export default function App() {
  const ready = useDesk((s) => s.ready);
  const layoutOpen = useDesk((s) => s.layoutPending.length > 0);
  const hasProjects = useDesk((s) => s.projects.length > 0);
  /** Bố cục đi sau lựa chọn của người dùng: trang Claude mờ hẳn rồi khung Studio mới giãn ra. */
  const [claudeShown, setClaudeShown] = useState(() => useDesk.getState().showClaude);
  const [claudeFaded, setClaudeFaded] = useState(false);
  const claudePresence = usePresence(claudeShown);
  /** Đang trượt khung: cửa sổ WebView2 được chỉnh kích thước theo từng khung hình. */
  const animatingRef = useRef(false);
  const panesRef = useRef('');
  const loadError = useDesk((s) => s.loadError);
  const modal = useDesk((s) => s.modal);
  const confirm = useDesk((s) => s.confirm);
  const dropActive = useDesk((s) => s.dropActive);
  const showStudio = useDesk((s) => s.showStudio);
  const showClaude = useDesk((s) => s.showClaude);
  const studioRatio = useDesk((s) => s.studioRatio);
  const bottomOpen = useDesk((s) => s.bottomOpen);
  const bottomHeight = useDesk((s) => s.bottomHeight);
  const activeProjectId = useDesk((s) => s.activeProjectId);
  const activeProjectName = useDesk((s) => selectActiveProject(s)?.name ?? null);
  const activeProfileId = useDesk((s) => {
    const project = s.activeProjectId ? s.projects.find((p) => p.id === s.activeProjectId) : null;
    return project?.active_profile_id ?? null;
  });
  const hasProfile = useDesk((s) => {
    const project = s.activeProjectId ? s.projects.find((p) => p.id === s.activeProjectId) : null;
    const profileId = project?.active_profile_id;
    return !!profileId && s.profiles.some((p) => p.id === profileId);
  });
  const claudeSyncTick = useDesk((s) => s.claudeSyncTick);

  const workspaceRef = useRef<HTMLDivElement>(null);
  const claudeBodyRef = useRef<HTMLDivElement>(null);
  const lastBoundsRef = useRef<PaneBounds | null>(null);
  const syncTimerRef = useRef<number | null>(null);
  const syncRafRef = useRef<number | null>(null);
  const lastClaudeErrorRef = useRef<string | null>(null);

  // -------------------------------------------------------------------------
  // Khởi động + lắng nghe sự kiện từ backend
  // -------------------------------------------------------------------------
  useEffect(() => {
    void useDesk.getState().init();

    let disposed = false;
    const cleanups: UnlistenFn[] = [];
    const add = (pending: Promise<UnlistenFn>) => {
      pending
        .then((unlisten) => {
          if (disposed) unlisten();
          else cleanups.push(unlisten);
        })
        .catch(() => undefined);
    };

    add(
      listen('downloads://changed', () => {
        void useDesk.getState().refreshDownloads();
      }),
    );
    add(
      listen<DownloadRecord>('downloads://ready', (event) => {
        useDesk.getState().handleDownloadReady(event.payload);
      }),
    );
    add(
      listen<DownloadFailedEvent>('downloads://failed', (event) => {
        useDesk.getState().handleDownloadFailed(event.payload.project_id ?? null, event.payload.error);
      }),
    );
    add(
      listen<ClaudeNavigatedEvent>('claude://navigated', (event) => {
        applyClaudeNavigated(event.payload);
      }),
    );

    return () => {
      disposed = true;
      for (const unlisten of cleanups) unlisten();
    };
  }, []);

  // -------------------------------------------------------------------------
  // Kéo thả file từ Windows vào ứng dụng (ZIP hoặc file rời) để xem lại
  // -------------------------------------------------------------------------
  const handleDroppedPaths = useCallback(async (paths: string[]) => {
    const store = useDesk.getState();
    store.setDropActive(false);
    if (paths.length === 0) return;
    const projectId = store.activeProjectId;
    if (!projectId) {
      store.toast('warn', 'Hãy chọn hoặc tạo một dự án trước khi thả file để xem lại.');
      return;
    }
    try {
      const records = await api.apiStageDroppedFiles(projectId, paths);
      if (records.length === 0) {
        store.toast('warn', 'Không có file nào được thêm vào lịch sử tải xuống.');
        return;
      }
      const names = records.map((r) => r.original_name);
      const latest = useDesk.getState();
      latest.log(
        'ok',
        `Đã nhận ${records.length} file kéo thả cho dự án “${latest.projects.find((p) => p.id === projectId)?.name ?? projectId}”: ${names.join(', ')}.`,
      );
      await latest.refreshDownloads();
      if (records.length === 1) {
        useDesk.getState().handleDownloadReady(records[0]);
      } else {
        useDesk.getState().toast('success', `Đã thêm ${records.length} file kéo thả vào lịch sử tải xuống.`);
        if (!useDesk.getState().modal) useDesk.getState().openModal({ kind: 'history' });
      }
    } catch (error) {
      const message = errorMessage(error);
      useDesk.getState().toast('error', message);
      useDesk.getState().log('error', `Nhận file kéo thả thất bại: ${message}`);
    }
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === 'enter' || payload.type === 'over') {
          const store = useDesk.getState();
          if (store.activeProjectId && !store.dropActive) store.setDropActive(true);
          if (!store.activeProjectId && store.dropActive) store.setDropActive(false);
        } else if (payload.type === 'drop') {
          void handleDroppedPaths(payload.paths ?? []);
        } else if (payload.type === 'leave') {
          if (useDesk.getState().dropActive) useDesk.getState().setDropActive(false);
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, [handleDroppedPaths]);

  // -------------------------------------------------------------------------
  // Phím tắt toàn cục
  // -------------------------------------------------------------------------
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const ctrl = event.ctrlKey || event.metaKey;
      if (!ctrl || event.altKey) return;
      const store = useDesk.getState();
      const key = event.key.toLowerCase();
      if (key === 'b' && !event.shiftKey) {
        if (event.repeat) return;
        event.preventDefault();
        store.setShowStudio(!store.showStudio);
      } else if (key === 'b' && event.shiftKey) {
        if (event.repeat) return;
        event.preventDefault();
        store.setShowClaude(!store.showClaude);
      } else if (event.key === '`' || event.code === 'Backquote') {
        if (event.repeat) return;
        event.preventDefault();
        store.toggleBottom();
      }
    };
    // Bắt ở pha capture để khung soạn thảo và khung ảnh không xử lý Ctrl+Shift+S như Ctrl+S.
    const onSaveAll = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || !event.shiftKey || event.code !== 'KeyS') return;
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) void saveAll();
    };
    window.addEventListener('keydown', onSaveAll, true);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('keydown', onSaveAll, true);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, []);

  // -------------------------------------------------------------------------
  // Đồng bộ cửa sổ Claude (WebView2) khớp khung .claude-pane-body
  // -------------------------------------------------------------------------
  /** Mỗi lúc chỉ một lệnh đồng bộ; bấm dồn thì chỉ giữ trạng thái mới nhất. */
  const syncPendingRef = useRef<Parameters<typeof api.apiClaudeSync> | null>(null);
  const syncRunningRef = useRef<Promise<void> | null>(null);

  const runClaudeSync = useCallback(async () => {
    let busySince = 0;
    while (syncPendingRef.current) {
      const args = syncPendingRef.current;
      syncPendingRef.current = null;
      let timer = 0;
      try {
        const result = await Promise.race([
          api.apiClaudeSync(...args),
          new Promise<never>((_, reject) => {
            timer = window.setTimeout(() => reject(new Error('CLAUDE_TIMEOUT')), 5000);
          }),
        ]);
        busySince = 0;
        lastClaudeErrorRef.current = null;
        if (useDesk.getState().claudeStuck) useDesk.setState({ claudeStuck: false });
        if (!syncPendingRef.current) useDesk.getState().applyClaudeSyncResult(result);
      } catch (error) {
        let message = errorMessage(error);
        if (message.includes('CLAUDE_BUSY')) {
          busySince ||= Date.now();
          if (Date.now() - busySince < 5000) {
            syncPendingRef.current ??= args;
            await new Promise((resolve) => window.setTimeout(resolve, 150));
            continue;
          }
        }
        if (message.includes('CLAUDE_BUSY') || message.includes('CLAUDE_TIMEOUT')) {
          useDesk.setState({ claudeStuck: true });
          message = 'Khung Claude không phản hồi. Bấm nút Tải lại trên thanh Claude để tạo lại.';
          syncPendingRef.current = null;
        }
        useDesk.getState().setClaudeError(message);
        if (lastClaudeErrorRef.current !== message) {
          lastClaudeErrorRef.current = message;
          useDesk.getState().log('error', `Không đồng bộ được khung Claude: ${message}`);
        }
      } finally {
        window.clearTimeout(timer);
      }
    }
  }, []);

  const callClaudeSync = useCallback(
    (projectId: string | null, profileId: string | null, bounds: PaneBounds | null, visible: boolean) => {
      syncPendingRef.current = [projectId, profileId, bounds, visible];
      syncRunningRef.current ??= runClaudeSync().finally(() => {
        syncRunningRef.current = null;
      });
      return syncRunningRef.current;
    },
    [runClaudeSync],
  );

  const doClaudeSync = useCallback(() => {
    if (animatingRef.current) return; // vòng lặp theo khung hình đang lo việc này
    const store = useDesk.getState();
    const project = selectActiveProject(store);
    const projectId = project?.id ?? null;
    const wantedProfileId = project?.active_profile_id ?? null;
    const profileReady = !!wantedProfileId && store.profiles.some((p) => p.id === wantedProfileId);
    const suspended = store.modal !== null || store.confirm !== null || store.dropActive || store.layoutPending.length > 0;

    let bounds: PaneBounds | null = null;
    const body = store.showClaude ? claudeBodyRef.current : null;
    if (body) {
      const rect = body.getBoundingClientRect();
      if (rect.width >= 40 && rect.height >= 40 && rect.left >= 0 && rect.top >= 0) {
        bounds = {
          x: Math.round(rect.left),
          y: Math.round(rect.top),
          width: Math.round(rect.width),
          height: Math.round(rect.height),
        };
        lastBoundsRef.current = bounds;
      }
    }
    if (!bounds) bounds = lastBoundsRef.current;

    const visible = !!projectId && profileReady && store.showClaude && !suspended;
    if (!bounds) {
      if (visible) return; // chưa đo được khung — ResizeObserver sẽ gọi lại
      if (projectId && profileReady) return;
      void callClaudeSync(projectId, null, null, false);
      return;
    }
    void callClaudeSync(projectId, profileReady ? wantedProfileId : null, bounds, visible);
  }, [callClaudeSync]);

  const scheduleClaudeSync = useCallback(() => {
    if (syncTimerRef.current !== null) return;
    syncTimerRef.current = window.setTimeout(() => {
      syncTimerRef.current = null;
      syncRafRef.current = window.requestAnimationFrame(() => {
        syncRafRef.current = null;
        doClaudeSync();
      });
    }, 24);
  }, [doClaudeSync]);

  useEffect(
    () => () => {
      if (syncTimerRef.current !== null) window.clearTimeout(syncTimerRef.current);
      if (syncRafRef.current !== null) window.cancelAnimationFrame(syncRafRef.current);
    },
    [],
  );

  // Phải đứng trước effect đồng bộ bên dưới để cờ được bật kịp.
  useEffect(() => {
    const panes = `${showStudio}|${showClaude}`;
    const previous = panesRef.current;
    if (previous === panes) return;
    panesRef.current = panes;
    if (previous === '') return;
    const claudeChanged = previous.split('|')[1] !== String(showClaude);
    if (!claudeChanged) {
      animatingRef.current = false;
      setClaudeFaded(false);
      setClaudeShown(showClaude);
      void api.apiClaudeSetOpacity(255).catch(() => {});
      scheduleClaudeSync();
      return;
    }
    animatingRef.current = true;
    let cancelled = false;
    const sleep = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));
    const fade = async (from: number, to: number) => {
      for (let step = 1; step <= 10 && !cancelled; step++) {
        await api.apiClaudeSetOpacity(Math.round(from + ((to - from) * step) / 10)).catch(() => {});
        await sleep(16);
      }
    };
    /** Đo khung hiện tại rồi áp cho cửa sổ Claude. */
    const place = async (visible: boolean) => {
      const store = useDesk.getState();
      const project = selectActiveProject(store);
      const profileId = project?.active_profile_id ?? null;
      const blocked =
        store.modal !== null || store.confirm !== null || store.dropActive || store.layoutPending.length > 0;
      if (!project || !profileId || blocked || !store.profiles.some((p) => p.id === profileId)) return;
      const rect = claudeBodyRef.current?.getBoundingClientRect();
      const wide = !!rect && rect.width >= 40 && rect.height >= 40;
      const bounds = wide
        ? {
            x: Math.round(rect.left),
            y: Math.round(rect.top),
            width: Math.round(rect.width),
            height: Math.round(rect.height),
          }
        : lastBoundsRef.current;
      if (bounds) await callClaudeSync(project.id, profileId, bounds, visible && wide);
    };
    const finish = async () => {
      if (cancelled) return;
      await api.apiClaudeSetOpacity(255).catch(() => {});
      animatingRef.current = false;
      scheduleClaudeSync();
    };
    const toggleClaude = async () => {
      setClaudeFaded(true);
      if (!showClaude) {
        await fade(255, 0);
        if (cancelled) return;
        await place(false);
        setClaudeShown(false);
        await sleep(PANE_MS + 40);
      } else {
        setClaudeShown(true);
        await api.apiClaudeSetOpacity(0).catch(() => {});
        await sleep(PANE_MS + 60); // chờ khung kéo ra xong
        if (cancelled) return;
        await place(true);
        await api.apiClaudeSetOpacity(0).catch(() => {});
        setClaudeFaded(false);
        await fade(0, 255);
      }
      await finish();
    };
    void toggleClaude();
    return () => {
      cancelled = true;
    };
  }, [showStudio, showClaude, callClaudeSync, scheduleClaudeSync]);

  useEffect(() => {
    if (!ready || loadError) return;
    scheduleClaudeSync();
  }, [
    ready,
    loadError,
    activeProjectId,
    activeProfileId,
    hasProfile,
    showClaude,
    showStudio,
    studioRatio,
    bottomOpen,
    bottomHeight,
    modal !== null,
    confirm !== null,
    dropActive,
    layoutOpen,
    claudeSyncTick,
    scheduleClaudeSync,
  ]);

  useEffect(() => {
    const el = claudeBodyRef.current;
    if (!el) return;
    const observer = new ResizeObserver(() => scheduleClaudeSync());
    observer.observe(el);
    return () => observer.disconnect();
  }, [claudeShown, activeProjectId, ready, loadError, scheduleClaudeSync]);

  useEffect(() => {
    window.addEventListener('resize', scheduleClaudeSync);
    return () => window.removeEventListener('resize', scheduleClaudeSync);
  }, [scheduleClaudeSync]);

  // -------------------------------------------------------------------------
  // Kéo splitter giữa Studio và Claude
  // -------------------------------------------------------------------------
  const startVerticalSplit = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const workspace = workspaceRef.current;
    if (!workspace) return;
    const target = event.currentTarget;
    const rect = workspace.getBoundingClientRect();
    target.setPointerCapture(event.pointerId);
    document.body.classList.add('resizing-h');
    const compute = (clientX: number) => {
      const minRatio = Math.max(MIN_PANE_SIDE, MIN_PANE_SIDE_PX / Math.max(1, rect.width));
      const maxRatio = 1 - minRatio;
      const raw = (clientX - rect.left) / Math.max(1, rect.width);
      useDesk.getState().setStudioRatio(Math.min(maxRatio, Math.max(minRatio, raw)));
    };
    const onMove = (ev: PointerEvent) => compute(ev.clientX);
    const onUp = () => {
      document.body.classList.remove('resizing-h');
      target.removeEventListener('pointermove', onMove);
      target.removeEventListener('pointerup', onUp);
      target.removeEventListener('pointercancel', onUp);
    };
    target.addEventListener('pointermove', onMove);
    target.addEventListener('pointerup', onUp);
    target.addEventListener('pointercancel', onUp);
  };

  const suspended = modal !== null || confirm !== null || dropActive || layoutOpen;
  const bothVisible = showStudio && claudeShown;
  const studioWidth = claudeShown ? `${(studioRatio * 100).toFixed(2)}%` : '100%';

  // -------------------------------------------------------------------------
  // Nội dung modal đang mở
  // -------------------------------------------------------------------------
  const closeModal = () => useDesk.getState().closeModal();
  let modalNode = null;
  if (modal) {
    switch (modal.kind) {
      case 'newProject':
        modalNode = <NewProjectModal onClose={closeModal} />;
        break;
      case 'adoptProject':
        modalNode = <AdoptProjectModal onClose={closeModal} />;
        break;
      case 'openProjectFile':
        modalNode = <OpenProjectFileModal onClose={closeModal} />;
        break;
      case 'renameProject':
        modalNode = <RenameProjectModal modal={modal} onClose={closeModal} />;
        break;
      case 'removeProject':
        modalNode = <RemoveProjectModal modal={modal} onClose={closeModal} />;
        break;
      case 'settings':
        modalNode = <SettingsModal onClose={closeModal} />;
        break;
      case 'github':
        modalNode = <GithubModal onClose={closeModal} />;
        break;
      case 'history':
        modalNode = <HistoryModal initialProjectId={modal.projectId} onClose={closeModal} />;
        break;
      case 'projectProfiles':
        modalNode = <ProjectProfilesModal modal={modal} onClose={closeModal} />;
        break;
      case 'review':
        modalNode =
          modal.projectId && modal.downloadId ? (
            <ReviewModal
              key={`${modal.projectId}:${modal.downloadId}`}
              projectId={modal.projectId}
              downloadId={modal.downloadId}
              onClose={closeModal}
            />
          ) : null;
        break;
      default:
        modalNode = null;
    }
  }

  return (
    <div className="app-shell">
      <ProjectRail />
      <div className="app-main">
        <TopBar />
        {!activeProjectId && hasProjects && <HomeScreen />}
        <div
          className="workspace"
          ref={workspaceRef}
          style={!activeProjectId && hasProjects ? { display: 'none' } : undefined}
        >
          {showStudio && (
            <div
              className="studio-wrap"
              style={{ width: studioWidth, flexBasis: studioWidth }}
            >
              <StudioPane />
            </div>
          )}
          {bothVisible && (
            <div
              className="vsplitter"
              role="separator"
              aria-orientation="vertical"
              aria-label="Kéo để thay đổi tỉ lệ Studio và Claude"
              title="Kéo để đổi tỉ lệ Studio / Claude · nhấp đúp để chia đôi"
              onPointerDown={startVerticalSplit}
              onDoubleClick={() => useDesk.getState().setStudioRatio(0.5)}
            >
              <span className="splitter-grip v" />
            </div>
          )}
          {claudePresence.render && (
            <div className={cx('claude-wrap', claudePresence.closing && 'closing', claudeFaded && 'faded')}>
              <ClaudePane bodyRef={claudeBodyRef} suspended={suspended} />
            </div>
          )}
        </div>
        <StatusBar />
        {modalNode}
        <LayoutMigration />
        {confirm && <ConfirmDialog key={confirm.title} />}
        <Toasts />
        {dropActive && (
          <div className="drop-overlay" aria-hidden="true">
            <div className="drop-card">
              <div className="drop-icon">
                <FolderInput size={34} />
              </div>
              <h2>Thả file để xem lại &amp; áp dụng</h2>
              <p>
                File ZIP hoặc file rời từ Claude sẽ được sao chép vào lịch sử tải xuống của dự án{' '}
                <b>“{activeProjectName}”</b> rồi mở màn hình xem lại — <b>chưa ghi gì</b> vào source cho tới khi bạn xác
                nhận.
              </p>
            </div>
          </div>
        )}
        {(!ready || loadError) && (
          <div className="boot-overlay">
            <div className="boot-card">
              <img src={logo} alt="" className="boot-logo" />
              <h1>Claude Project Desk</h1>
              {loadError ? (
                <>
                  <p className="boot-error">{loadError}</p>
                  <button
                    type="button"
                    className="btn primary"
                    onClick={() => {
                      useDesk.setState({ ready: false, loadError: null });
                      void useDesk.getState().init();
                    }}
                  >
                    <RefreshCw size={14} /> Thử khởi động lại
                  </button>
                </>
              ) : (
                <p className="boot-loading">
                  <Spinner size={14} /> Đang khởi động…
                </p>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
