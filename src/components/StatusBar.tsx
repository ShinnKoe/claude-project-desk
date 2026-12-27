import { useEffect, useState } from 'react';
import { Cloud, EyeOff, GitBranch, HardDriveDownload, UserRound } from 'lucide-react';
import { selectActiveProfile, selectActiveProject, selectActiveGit, selectPendingDownloads, useDesk } from '../store';
import { cx, formatDateTime } from '../utils';

export function StatusBar() {
  const project = useDesk(selectActiveProject);
  const profile = useDesk(selectActiveProfile);
  const git = useDesk(selectActiveGit);
  const claude = useDesk((s) => s.claude);
  const version = useDesk((s) => s.version);
  const downloadsRoot = useDesk((s) => s.downloadsRootEffective);
  const pending = useDesk(selectPendingDownloads);
  const showClaude = useDesk((s) => s.showClaude);
  const openModal = useDesk((s) => s.openModal);
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  const claudeText = !showClaude
    ? 'Claude: đang ẩn'
    : claude.error
      ? 'Claude: lỗi đồng bộ'
      : claude.visible
        ? 'Claude: đang hiển thị'
        : project?.active_profile_id
          ? 'Claude: đang chuẩn bị'
          : 'Claude: chưa gắn hồ sơ';

  return (
    <footer className="statusbar">
      <div className="status-left">
        <span className="status-item strong" title={project?.source_path ?? ''}>
          <span className={cx('status-dot', project ? 'on' : 'off')} />
          {project ? project.name : 'Chưa chọn dự án'}
        </span>
        {project && (
          <span className="status-item" title={profile ? `Hồ sơ: ${profile.name}\n${profile.data_dir}` : 'Chưa gắn hồ sơ Claude'}>
            <UserRound size={12} /> {profile ? profile.name : 'Chưa gắn hồ sơ'}
          </span>
        )}
      </div>
      <div className="status-center">
        {git?.is_repo && (
          <span
            className="status-item clickable"
            title="Xem thay đổi Git"
            onClick={() => {
              useDesk.getState().setSidePanel('git');
              if (!useDesk.getState().showStudio) useDesk.getState().setShowStudio(true);
            }}
          >
            <GitBranch size={12} /> {git.branch ?? (git.detached ? 'HEAD tách rời' : '—')}
            {git.files.length > 0 ? ` · ${git.files.length} thay đổi` : ' · sạch'}
            {git.ahead > 0 ? ` · ↑${git.ahead}` : ''}
            {git.behind > 0 ? ` · ↓${git.behind}` : ''}
          </span>
        )}
        <button
          type="button"
          className="status-item clickable plain"
          onClick={() => openModal({ kind: 'history' })}
          title={`Thư mục tải xuống: ${downloadsRoot}`}
        >
          <HardDriveDownload size={12} /> {pending.length > 0 ? `${pending.length} file chờ xem lại` : 'Không có file chờ áp dụng'}
        </button>
      </div>
      <div className="status-right">
        <span className={cx('status-item', showClaude && claude.visible ? 'ok' : 'muted')} title={claude.error ?? ''}>
          {showClaude && claude.visible ? <Cloud size={12} /> : <EyeOff size={12} />} {claudeText}
        </span>
        <span className="status-item muted" title={`Cập nhật lúc ${formatDateTime(now.toISOString())}`}>
          v{version}
        </span>
      </div>
    </footer>
  );
}
