import { useState } from 'react';
import { Check, Link2, Plus, Unlink, UserRound, UsersRound } from 'lucide-react';
import { apiCreateProfile, apiLinkProjectProfile, apiSetProjectActiveProfile, apiUnlinkProjectProfile } from '../api';
import { useDesk, type ModalState } from '../store';
import { cx, errorMessage } from '../utils';
import { lastUsed } from '../profileUsage';

type SortKey = 'least' | 'stale' | 'name';
const SORTS: [SortKey, string][] = [
  ['least', 'Ít dự án nhất'],
  ['stale', 'Lâu chưa dùng nhất'],
  ['name', 'Tên A → Z'],
];
const SORT_KEY = 'cpd-unlinked-sort';
import { Modal, Notice, Spinner } from '../components/Modal';

export function ProjectProfilesModal({ modal, onClose }: { modal: ModalState; onClose: () => void }) {
  const project = useDesk(
    (s) => s.projects.find((p) => p.id === (modal.projectId ?? s.activeProjectId)) ?? null,
  );
  const profiles = useDesk((s) => s.profiles);
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const toast = useDesk((s) => s.toast);
  const log = useDesk((s) => s.log);
  const openModal = useDesk((s) => s.openModal);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [newName, setNewName] = useState('');
  const projects = useDesk((s) => s.projects);
  const [sort, setSort] = useState<SortKey>(() => (localStorage.getItem(SORT_KEY) as SortKey) || 'least');

  if (!project) {
    return (
      <Modal title="Hồ sơ Claude của dự án" icon={<UsersRound size={18} />} onClose={onClose} width={640}>
        <Notice kind="info">Chưa chọn dự án nào. Hãy chọn một dự án trong thanh bên trái trước.</Notice>
      </Modal>
    );
  }

  const run = async (key: string, action: () => Promise<unknown>, successMessage: string, logMessage: string) => {
    if (busy) return;
    setBusy(key);
    setError(null);
    try {
      await action();
      await refreshBootstrap();
      log('ok', logMessage);
      toast('success', successMessage);
    } catch (err) {
      const message = errorMessage(err);
      setError(message);
      toast('error', message);
    } finally {
      setBusy(null);
    }
  };

  const linkedIds = new Set(project.profiles.map((p) => p.id));
  const localById = new Map(profiles.map((p) => [p.id, p] as const));
  const used = lastUsed();
  const countOf = (id: string) => projects.filter((p) => p.profiles.some((r) => r.id === id)).length;
  const unlinked = profiles
    .filter((p) => !linkedIds.has(p.id))
    .sort((a, b) => {
      const byName = a.name.localeCompare(b.name, 'vi');
      if (sort === 'least') return countOf(a.id) - countOf(b.id) || byName;
      // Chưa ghi nhận lần dùng nào được coi là lâu nhất.
      if (sort === 'stale') return (used[a.id] ?? 0) - (used[b.id] ?? 0) || byName;
      return byName;
    });
  const activeId = project.active_profile_id;

  const createAndLink = async () => {
    const name = newName.trim();
    if (!name) {
      setError('Nhập tên hồ sơ mới.');
      return;
    }
    await run(
      'create',
      async () => {
        const profile = await apiCreateProfile(name);
        await apiLinkProjectProfile(project.id, profile.id);
        setNewName('');
      },
      `Đã tạo và gắn hồ sơ “${name}”.`,
      `Tạo hồ sơ Claude “${name}” và gắn vào dự án “${project.name}”.`,
    );
  };

  return (
    <Modal
      title="Hồ sơ Claude của dự án"
      subtitle={`Dự án “${project.name}” · mỗi hồ sơ có dữ liệu WebView2 riêng, nhiều dự án có thể dùng chung một hồ sơ.`}
      icon={<UsersRound size={18} />}
      onClose={onClose}
      width={680}
      footer={
        <>
          <button type="button" className="btn ghost" onClick={() => openModal({ kind: 'settings' })}>
            Quản lý tất cả hồ sơ…
          </button>
          <span className="grow" />
          <button type="button" className="btn primary" onClick={onClose}>
            Xong
          </button>
        </>
      }
    >
      <div className="stack">
        {error && <Notice kind="error">{error}</Notice>}

        <section>
          <h3 className="section-title">Hồ sơ đang gắn với dự án</h3>
          {project.profiles.length === 0 && (
            <Notice kind="warn">
              Dự án chưa gắn hồ sơ Claude nào. Khung Claude sẽ chưa mở được cho tới khi bạn gắn ít nhất một hồ sơ.
            </Notice>
          )}
          <div className="profile-cards">
            {project.profiles.map((ref) => {
              const local = localById.get(ref.id);
              const isActive = ref.id === activeId;
              const name = local?.name ?? ref.name;
              return (
                <div key={ref.id} className={cx('profile-card', isActive && 'active', !local && 'missing')}>
                  <div className="profile-avatar">
                    {isActive ? <Check size={16} /> : <UserRound size={16} />}
                  </div>
                  <div className="profile-info">
                    <div className="profile-name-line">
                      <strong>{name}</strong>
                      {isActive && <span className="badge accent">Đang dùng</span>}
                      {!local && <span className="badge warn">Chưa có trên máy này</span>}
                    </div>
                    {!local && (
                      <small className="warn-text">
                        Hồ sơ từ máy khác: bỏ gắn rồi dùng hoặc tạo hồ sơ trên máy này.
                      </small>
                    )}
                    {ref.chat_url ? (
                      <small className="profile-chat" title={ref.chat_url}>
                        <code>{ref.chat_url}</code>
                      </small>
                    ) : (
                      <small>Chưa lưu chat</small>
                    )}
                  </div>
                  <div className="profile-actions">
                    {!isActive && local && (
                      <button
                        type="button"
                        className="btn small primary"
                        disabled={!!busy}
                        onClick={() =>
                          void run(
                            `use-${ref.id}`,
                            () => apiSetProjectActiveProfile(project.id, ref.id),
                            `Đã chuyển dự án sang hồ sơ “${name}”.`,
                            `Dự án “${project.name}” chuyển sang hồ sơ Claude “${name}”.`,
                          )
                        }
                      >
                        {busy === `use-${ref.id}` ? <Spinner size={12} /> : <Check size={13} />} Dùng hồ sơ này
                      </button>
                    )}
                    <button
                      type="button"
                      className="btn small ghost"
                      disabled={!!busy}
                      onClick={() =>
                        void run(
                          `unlink-${ref.id}`,
                          () => apiUnlinkProjectProfile(project.id, ref.id),
                          `Đã bỏ gắn hồ sơ “${name}” khỏi dự án.`,
                          `Bỏ gắn hồ sơ “${name}” khỏi dự án “${project.name}” (không xóa dữ liệu hồ sơ).`,
                        )
                      }
                      title="Chỉ bỏ liên kết khỏi dự án; dữ liệu hồ sơ và các dự án khác dùng hồ sơ này không bị ảnh hưởng"
                    >
                      {busy === `unlink-${ref.id}` ? <Spinner size={12} /> : <Unlink size={13} />} Bỏ gắn
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </section>

        {unlinked.length > 0 && (
          <section>
            <div className="profile-toolbar">
              <h3 className="section-title">Hồ sơ có sẵn trên máy này (chưa gắn)</h3>
              <select
                value={sort}
                aria-label="Sắp xếp hồ sơ chưa gắn"
                onChange={(e) => {
                  setSort(e.target.value as SortKey);
                  localStorage.setItem(SORT_KEY, e.target.value);
                }}
              >
                {SORTS.map(([key, label]) => (
                  <option key={key} value={key}>
                    {label}
                  </option>
                ))}
              </select>
            </div>
            <div className="link-list">
              {unlinked.map((profile) => (
                <div key={profile.id} className="link-row">
                  <div className="profile-avatar ghost">
                    <UserRound size={15} />
                  </div>
                  <div className="profile-info">
                    <strong>{profile.name}</strong>
                    <small title={profile.data_dir}>
                      {countOf(profile.id)} dự án · <code>{profile.id}</code>
                    </small>
                  </div>
                  <button
                    type="button"
                    className="btn small"
                    disabled={!!busy}
                    onClick={() =>
                      void run(
                        `link-${profile.id}`,
                        () => apiLinkProjectProfile(project.id, profile.id),
                        `Đã gắn hồ sơ “${profile.name}” vào dự án.`,
                        `Gắn hồ sơ Claude “${profile.name}” vào dự án “${project.name}”.`,
                      )
                    }
                  >
                    {busy === `link-${profile.id}` ? <Spinner size={12} /> : <Link2 size={13} />} Gắn vào dự án
                  </button>
                </div>
              ))}
            </div>
          </section>
        )}

        <section>
          <h3 className="section-title">Tạo hồ sơ Claude mới &amp; gắn ngay</h3>
          <div className="field-row">
            <input
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              placeholder="vd: Tài khoản công việc"
              disabled={busy === 'create'}
              maxLength={60}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void createAndLink();
                }
              }}
            />
            <button
              type="button"
              className="btn primary"
              disabled={!!busy || !newName.trim()}
              onClick={() => void createAndLink()}
            >
              {busy === 'create' ? <Spinner size={13} /> : <Plus size={14} />} Tạo &amp; gắn
            </button>
          </div>
          <span className="field-hint">
            Hồ sơ mới có thư mục dữ liệu WebView2 riêng trong <code>%APPDATA%\\com.claudeprojectdesk.app\\webview-profiles</code>.
            Bạn sẽ tự đăng nhập Claude trong khung bên phải.
          </span>
        </section>
      </div>
    </Modal>
  );
}
