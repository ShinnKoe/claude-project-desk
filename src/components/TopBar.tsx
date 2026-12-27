import { FolderGit2, Github, History, PanelLeft, PanelRight, Settings, UsersRound } from 'lucide-react';
import { selectActiveProject, selectPendingDownloads, useDesk } from '../store';
import { cx } from '../utils';

export function TopBar() {
  const project = useDesk(selectActiveProject);
  const showStudio = useDesk((s) => s.showStudio);
  const showClaude = useDesk((s) => s.showClaude);
  const setShowStudio = useDesk((s) => s.setShowStudio);
  const setShowClaude = useDesk((s) => s.setShowClaude);
  const openModal = useDesk((s) => s.openModal);
  const pending = useDesk(selectPendingDownloads);

  return (
    <header className="topbar">
      <div className="topbar-project">
        {project ? (
          <>
            <span className="topbar-project-name" title={project.name}>
              {project.name}
            </span>
            <span className="topbar-path" title={project.source_path}>
              <FolderGit2 size={13} />
              <span>{project.source_path}</span>
            </span>
          </>
        ) : (
          <span className="topbar-project-name muted">Chưa có dự án</span>
        )}
      </div>
      <div className="topbar-actions">
        <button
          type="button"
          className={cx('top-btn', showStudio && 'active')}
          onClick={() => setShowStudio(!showStudio)}
          title={showStudio ? 'Ẩn studio (Ctrl+B)' : 'Hiện studio (Ctrl+B)'}
        >
          <PanelLeft size={16} />
          <span>Studio</span>
        </button>
        <button
          type="button"
          className={cx('top-btn', showClaude && 'active')}
          onClick={() => setShowClaude(!showClaude)}
          title={showClaude ? 'Ẩn khung Claude (Ctrl+Shift+B)' : 'Hiện khung Claude (Ctrl+Shift+B)'}
        >
          <PanelRight size={16} />
          <span>Claude</span>
        </button>
        <span className="top-sep" />
        <button
          type="button"
          className="top-btn"
          onClick={() => openModal({ kind: 'history' })}
          title="Lịch sử tải xuống — xem lại & áp dụng file Claude đã tạo"
        >
          <History size={16} />
          <span>Lịch sử tải</span>
          {pending.length > 0 && <span className="badge accent">{pending.length}</span>}
        </button>
        <button
          type="button"
          className="top-btn"
          onClick={() => openModal({ kind: 'github' })}
          title="Tài khoản GitHub, tạo/chọn repo, clone"
        >
          <Github size={16} />
          <span>GitHub</span>
        </button>
        <button
          type="button"
          className="top-btn"
          onClick={() => openModal({ kind: 'projectProfiles' })}
          disabled={!project}
          title="Hồ sơ Claude liên kết với dự án"
        >
          <UsersRound size={16} />
          <span>Hồ sơ</span>
        </button>
        <button
          type="button"
          className="top-btn"
          onClick={() => openModal({ kind: 'settings' })}
          title="Cài đặt"
        >
          <Settings size={16} />
        </button>
      </div>
    </header>
  );
}
