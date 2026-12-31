import { useState, type RefObject } from 'react';
import {
  AlertTriangle,
  EyeOff,
  Loader2,
  Pin,
  RefreshCw,
  ShieldCheck,
  SquarePen,
  UsersRound,
} from 'lucide-react';
import { apiClaudeOpenUrl, apiClaudePinChat, apiClaudeReload, apiClaudeReset } from '../api';
import { selectActiveProfile, selectActiveProject, useDesk } from '../store';
import { cx, errorMessage } from '../utils';
import claudeIcon from '../assets/icons/claude.png';

interface ClaudePaneProps {
  bodyRef: RefObject<HTMLDivElement>;
  suspended: boolean;
}

export function ClaudePane({ bodyRef, suspended }: ClaudePaneProps) {
  const project = useDesk(selectActiveProject);
  const profile = useDesk(selectActiveProfile);
  const profiles = useDesk((s) => s.profiles);
  const claude = useDesk((s) => s.claude);
  const openModal = useDesk((s) => s.openModal);
  const applyClaudeSyncResult = useDesk((s) => s.applyClaudeSyncResult);
  const bumpClaudeSync = useDesk((s) => s.bumpClaudeSync);
  const log = useDesk((s) => s.log);
  const toast = useDesk((s) => s.toast);
  const [opening, setOpening] = useState(false);
  const [reloading, setReloading] = useState(false);

  const profileId = project?.active_profile_id ?? null;
  const linkedRef = project?.profiles.find((p) => p.id === profileId) ?? null;
  const profileMissing = !!profileId && !profile;

  const handlePinChat = async () => {
    if (!project || !profileId) return;
    try {
      const chat = await apiClaudePinChat();
      useDesk.setState((s) => ({
        projects: s.projects.map((p) =>
          p.id !== project.id
            ? p
            : { ...p, profiles: p.profiles.map((r) => (r.id === profileId ? { ...r, chat_url: chat } : r)) },
        ),
      }));
      log('ok', `Đã đặt chat gốc: ${chat}`);
      toast('success', 'Đã đặt đoạn chat này làm chat gốc.');
    } catch (error) {
      toast('warn', errorMessage(error));
    }
  };

  const handleNewChat = async () => {
    if (opening) return;
    setOpening(true);
    try {
      const result = await apiClaudeOpenUrl('https://claude.ai/new');
      applyClaudeSyncResult(result);
      log('info', 'Mở chat mới trên Claude.');
      bumpClaudeSync();
    } catch (error) {
      const message = errorMessage(error);
      toast('error', message);
      bumpClaudeSync();
    } finally {
      setOpening(false);
    }
  };

  const handleReload = async () => {
    if (reloading) return;
    setReloading(true);
    try {
      if (useDesk.getState().claudeStuck) {
        await apiClaudeReset();
        useDesk.setState({ claudeStuck: false });
        useDesk.getState().bumpClaudeSync();
      } else {
        await apiClaudeReload();
      }
      log('info', 'Đã tải lại khung Claude.');
    } catch (error) {
      toast('error', errorMessage(error));
    } finally {
      setReloading(false);
    }
  };

  let placeholder;
  if (!project) {
    placeholder = (
      <div className="claude-placeholder">
        <div className="claude-orb small" />
        <h3>Chưa có dự án</h3>
        <p>Tạo hoặc mở một dự án để bắt đầu chat với Claude trong khung bên phải.</p>
      </div>
    );
  } else if (!profileId) {
    placeholder = (
      <div className="claude-placeholder">
        <div className="claude-orb small" />
        <h3>Dự án chưa gắn hồ sơ Claude</h3>
        <p>
          Mỗi hồ sơ Claude có dữ liệu WebView2 riêng (đăng nhập riêng). Gắn một hồ sơ để mở Claude cho dự án này.
        </p>
        <button
          type="button"
          className="btn primary"
          onClick={() => openModal({ kind: 'projectProfiles' })}
        >
          <UsersRound size={15} /> Gắn hồ sơ Claude
        </button>
      </div>
    );
  } else if (profileMissing) {
    placeholder = (
      <div className="claude-placeholder">
        <div className="claude-orb small warn" />
        <h3>Hồ sơ Claude chưa có trên máy này</h3>
        <p>
          Dự án đang liên kết với hồ sơ <code>{profileId}</code> (tên gợi ý: {linkedRef?.name ?? 'không rõ'}), nhưng hồ
          sơ này chưa tồn tại trong dữ liệu cục bộ của máy. Hãy mở “Hồ sơ Claude của dự án” để tạo / liên kết hồ sơ
          trên máy này.
        </p>
        <button
          type="button"
          className="btn primary"
          onClick={() => openModal({ kind: 'projectProfiles' })}
        >
          <UsersRound size={15} /> Quản lý hồ sơ dự án
        </button>
      </div>
    );
  } else if (suspended) {
    placeholder = (
      <div className="claude-placeholder">
        <EyeOff size={30} />
        <h3>Claude tạm ẩn</h3>
        <p>Cửa sổ Claude được ẩn trong lúc hộp thoại hoặc lớp kéo thả đang mở để tránh che khuất và tránh thao tác nhầm.</p>
      </div>
    );
  } else {
    placeholder = (
      <div className="claude-placeholder">
        <div className={cx('claude-orb', claude.error && 'warn')} />
        <h3>{claude.error ? 'Khung Claude gặp sự cố' : 'Claude đang được neo tại đây'}</h3>
        {claude.error ? (
          <>
            <p className="claude-error">{claude.error}</p>
            <button type="button" className="btn primary" onClick={bumpClaudeSync}>
              <RefreshCw size={14} /> Thử đồng bộ lại
            </button>
          </>
        ) : (
          <>
            <p>
              Cửa sổ WebView2 thật đang được gắn khít vào khung này. Bạn tự đăng nhập và tự chat với Claude — ứng dụng
              <b> không tự động hóa, không chèn script, không đọc cookie hay mật khẩu</b>.
            </p>
            <div className="claude-wait">
              <Loader2 size={14} className="spin" /> Đang chờ WebView2 sẵn sàng…
            </div>
            <button type="button" className="btn small ghost" onClick={bumpClaudeSync}>
              <RefreshCw size={13} /> Đồng bộ lại vị trí
            </button>
          </>
        )}
      </div>
    );
  }

  return (
    <section className="claude-pane" aria-label="Claude">
      <header className="claude-pane-header">
        <div className="claude-title">
          <img src={claudeIcon} alt="" className="pane-icon" />
          <div className="claude-title-text">
            <strong>Claude</strong>
            <small>WebView2</small>
          </div>
        </div>
        <div className="claude-meta">
          {!profile && profileId ? (
            <span className="chip warn-chip" title="Hồ sơ chưa có trên máy này">
              <AlertTriangle size={12} /> Thiếu hồ sơ
            </span>
          ) : null}
        </div>
        <div className="claude-actions">
          <button
            type="button"
            className="icon-btn"
            onClick={() => void handlePinChat()}
            disabled={!profile || suspended}
            title="Đặt đoạn chat đang mở làm chat gốc của dự án"
          >
            <Pin size={15} />
          </button>
          <button
            type="button"
            className="icon-btn"
            onClick={() => void handleNewChat()}
            disabled={!profile || suspended || opening}
            title="Mở chat mới trên Claude (https://claude.ai/new)"
          >
            {opening ? <Loader2 size={14} className="spin" /> : <SquarePen size={15} />}
          </button>
          <button
            type="button"
            className="icon-btn"
            onClick={() => void handleReload()}
            disabled={!profile || suspended || reloading}
            title="Tải lại trang Claude"
          >
            {reloading ? <Loader2 size={14} className="spin" /> : <RefreshCw size={15} />}
          </button>
        </div>
      </header>
      <div className="claude-pane-body" ref={bodyRef} id="claude-pane-body">
        {placeholder}
        <div className="claude-footnote">
          <ShieldCheck size={12} /> Dữ liệu đăng nhập &amp; phiên Claude chỉ nằm trong hồ sơ WebView2 cục bộ · Không tự
          động hóa claude.ai
        </div>
      </div>
    </section>
  );
}
