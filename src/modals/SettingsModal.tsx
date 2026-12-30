import { useEffect, useState } from 'react';
import {
  Check,
  ChevronRight,
  Copy,
  FolderOpen,
  HardDriveDownload,
  Info,
  Pencil,
  Plus,
  RotateCcw,
  Settings as SettingsIcon,
  ShieldCheck,
  Trash2,
  UserRound,
  X,
} from 'lucide-react';
import {
  apiCreateProfile,
  apiDeleteProfile,
  apiRenameProfile,
  apiSetDownloadsRoot,
  copyToClipboard,
  pickFolder,
} from '../api';
import { useDesk } from '../store';
import { cx, errorMessage, formatDateTime } from '../utils';
import { Modal, Notice, Spinner } from '../components/Modal';
import { lastUsed } from '../profileUsage';
import { SystemSettings } from './SystemSettings';
import { selectActiveProject } from '../store';

type SortKey = 'recent' | 'name' | 'most' | 'least';
const SORTS: [SortKey, string][] = [
  ['recent', 'Dùng gần đây'],
  ['name', 'Tên A → Z'],
  ['most', 'Nhiều dự án'],
  ['least', 'Ít dự án'],
];
const SORT_KEY = 'cpd-profile-sort';

function ago(time?: number) {
  if (!time) return 'chưa ghi nhận';
  const minutes = Math.floor((Date.now() - time) / 60000);
  if (minutes < 1) return 'vừa xong';
  if (minutes < 60) return `${minutes} phút trước`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)} giờ trước`;
  return `${Math.floor(minutes / 1440)} ngày trước`;
}

export function SettingsModal({ onClose }: { onClose: () => void }) {
  const settings = useDesk((s) => s.settings);
  const effectiveRoot = useDesk((s) => s.downloadsRootEffective);
  const profiles = useDesk((s) => s.profiles);
  const projects = useDesk((s) => s.projects);
  const appDataDir = useDesk((s) => s.appDataDir);
  const version = useDesk((s) => s.version);
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const askConfirm = useDesk((s) => s.askConfirm);
  const toast = useDesk((s) => s.toast);
  const log = useDesk((s) => s.log);

  const [rootInput, setRootInput] = useState(settings.downloads_root ?? '');
  const [rootBusy, setRootBusy] = useState(false);
  const [rootError, setRootError] = useState<string | null>(null);

  const [newProfileName, setNewProfileName] = useState('');
  const [profileBusy, setProfileBusy] = useState<string | null>(null);
  const [profileError, setProfileError] = useState<string | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState('');
  const [tab, setTab] = useState<'general' | 'system'>('general');
  const [sort, setSort] = useState<SortKey>(() => (localStorage.getItem(SORT_KEY) as SortKey) || 'recent');
  const [expanded, setExpanded] = useState<string[]>([]);
  const inUseId = useDesk((s) => (s.showClaude ? selectActiveProject(s)?.active_profile_id ?? null : null));

  useEffect(() => {
    setRootInput(settings.downloads_root ?? '');
  }, [settings.downloads_root]);

  const saveRoot = async (value: string | null) => {
    if (rootBusy) return;
    setRootBusy(true);
    setRootError(null);
    try {
      await apiSetDownloadsRoot(value && value.trim() ? value.trim() : null);
      await refreshBootstrap();
      if (value && value.trim()) {
        log('ok', `Đặt thư mục tải xuống tùy chỉnh: ${value.trim()}.`);
        toast('success', 'Đã lưu thư mục tải xuống mới.');
      } else {
        log('ok', 'Đặt lại thư mục tải xuống mặc định trong dữ liệu ứng dụng.');
        toast('success', 'Đã đặt lại thư mục tải xuống mặc định.');
      }
    } catch (err) {
      const message = errorMessage(err);
      setRootError(message);
      toast('error', message);
    } finally {
      setRootBusy(false);
    }
  };

  const pickRoot = async () => {
    try {
      const folder = await pickFolder('Chọn thư mục lưu file Claude tải về');
      if (folder) {
        setRootInput(folder);
        setRootError(null);
      }
    } catch (err) {
      setRootError(errorMessage(err));
    }
  };

  const addProfile = async () => {
    const name = newProfileName.trim();
    if (!name || profileBusy) return;
    setProfileBusy('create');
    setProfileError(null);
    try {
      const profile = await apiCreateProfile(name);
      await refreshBootstrap();
      setNewProfileName('');
      log('ok', `Đã tạo hồ sơ Claude “${profile.name}”.`);
      toast('success', `Đã tạo hồ sơ “${profile.name}”. Gắn hồ sơ vào dự án trong “Hồ sơ”.`);
    } catch (err) {
      const message = errorMessage(err);
      setProfileError(message);
      toast('error', message);
    } finally {
      setProfileBusy(null);
    }
  };

  const saveRename = async (profileId: string) => {
    const name = editingName.trim();
    if (!name) {
      setProfileError('Tên hồ sơ không được để trống.');
      return;
    }
    setProfileBusy(`rename-${profileId}`);
    setProfileError(null);
    try {
      const profile = await apiRenameProfile(profileId, name);
      await refreshBootstrap();
      setEditingId(null);
      log('ok', `Đổi tên hồ sơ Claude thành “${profile.name}”.`);
      toast('success', 'Đã đổi tên hồ sơ.');
    } catch (err) {
      const message = errorMessage(err);
      setProfileError(message);
      toast('error', message);
    } finally {
      setProfileBusy(null);
    }
  };

  const confirmDelete = (profileId: string, name: string) => {
    const usedBy = projects.filter(
      (p) => p.profiles.some((r) => r.id === profileId),
    ).length;
    askConfirm({
      title: `Xóa hồ sơ “${name}”?`,
      message:
        `Hồ sơ này sẽ bị gỡ khỏi ${usedBy} dự án đang dùng và thư mục dữ liệu WebView2 của hồ sơ (cookie, phiên đăng nhập Claude, bộ nhớ đệm) sẽ bị xóa khỏi máy này. ` +
        'Các hồ sơ khác và file source của dự án không bị ảnh hưởng.',
      confirmLabel: 'Xóa hồ sơ & dữ liệu',
      danger: true,
      onConfirm: async () => {
        setProfileBusy(`delete-${profileId}`);
        setProfileError(null);
        try {
          const result = await apiDeleteProfile(profileId);
          await refreshBootstrap();
          if (result.warning) {
            log('warn', `Xóa hồ sơ “${name}”: ${result.warning}`);
            toast('warn', result.warning);
          } else {
            log('ok', `Đã xóa hồ sơ Claude “${name}” và dữ liệu cục bộ.`);
            toast('success', `Đã xóa hồ sơ “${name}”.`);
          }
          if (editingId === profileId) setEditingId(null);
        } catch (err) {
          const message = errorMessage(err);
          setProfileError(message);
          toast('error', message);
        } finally {
          setProfileBusy(null);
        }
      },
    });
  };

  const used = lastUsed();
  const countOf = (id: string) => projects.filter((p) => p.profiles.some((r) => r.id === id)).length;
  const sorted = [...profiles].sort((a, b) => {
    const byName = a.name.localeCompare(b.name, 'vi');
    if (sort === 'most') return countOf(b.id) - countOf(a.id) || byName;
    if (sort === 'least') return countOf(a.id) - countOf(b.id) || byName;
    if (sort === 'recent') {
      const time = (id: string) => (id === inUseId ? Date.now() : used[id] ?? 0);
      return time(b.id) - time(a.id) || byName;
    }
    return byName;
  });

  return (
    <Modal
      title="Cài đặt"
      subtitle="Thư mục tải xuống, hồ sơ Claude (WebView2) và thông tin bảo mật."
      icon={<SettingsIcon size={18} />}
      onClose={onClose}
      width={760}
      footer={
        <button type="button" className="btn primary" onClick={onClose}>
          Đóng
        </button>
      }
    >
      <div className="stack">
        <div className="view-switch">
          <button type="button" className={cx(tab === 'general' && 'active')} onClick={() => setTab('general')}>
            Chung
          </button>
          <button type="button" className={cx(tab === 'system' && 'active')} onClick={() => setTab('system')}>
            Hệ thống
          </button>
        </div>
        {tab === 'system' ? (
          <SystemSettings />
        ) : (
          <>
        <section>
          <h3 className="section-title">
            <HardDriveDownload size={15} /> Thư mục tải xuống của Claude
          </h3>
          <div className="card">
            <div className="kv">
              <span>Đang dùng</span>
              <code className="selectable" title={effectiveRoot}>
                {effectiveRoot}
              </code>
            </div>
            <div className="kv">
              <span>Quy tắc</span>
              <small>
                Mặc định: <code>&lt;dữ liệu ứng dụng&gt;\\downloads\\&lt;mã dự án&gt;\\</code>. Mỗi file tải về được lưu
                theo dự án đang mở tại lúc bắt đầu tải. Nếu trùng tên, ứng dụng thêm mốc thời gian — không bao giờ ghi
                đè. Thư mục tùy chỉnh <b>không được nằm trong source</b> của bất kỳ dự án nào.
              </small>
            </div>
            <div className="field">
              <span className="field-label">Thư mục tùy chỉnh (để trống = mặc định)</span>
              <div className="field-row">
                <input
                  value={rootInput}
                  onChange={(e) => setRootInput(e.target.value)}
                  placeholder={effectiveRoot}
                  spellCheck={false}
                  disabled={rootBusy}
                />
                <button type="button" className="btn" onClick={() => void pickRoot()} disabled={rootBusy}>
                  <FolderOpen size={14} /> Chọn…
                </button>
              </div>
            </div>
            {rootError && <Notice kind="error">{rootError}</Notice>}
            <div className="row-actions">
              <button
                type="button"
                className="btn primary"
                disabled={rootBusy || rootInput.trim() === (settings.downloads_root ?? '')}
                onClick={() => void saveRoot(rootInput)}
              >
                {rootBusy ? <Spinner size={13} /> : <Check size={14} />} Lưu thư mục
              </button>
              <button
                type="button"
                className="btn ghost"
                disabled={rootBusy || !settings.downloads_root}
                onClick={() => {
                  setRootInput('');
                  void saveRoot(null);
                }}
                title="Quay lại thư mục mặc định trong dữ liệu ứng dụng"
              >
                <RotateCcw size={14} /> Đặt lại mặc định
              </button>
            </div>
          </div>
        </section>

        <section>
          <h3 className="section-title">
            <UserRound size={15} /> Hồ sơ Claude (dữ liệu WebView2 riêng)
          </h3>
          <p className="section-desc">
            Mỗi hồ sơ là một thư mục dữ liệu WebView2 độc lập (cookie, phiên đăng nhập, bộ nhớ đệm) — dùng để đăng nhập
            nhiều tài khoản Claude. Nhiều dự án có thể dùng chung một hồ sơ; một dự án có thể gắn nhiều hồ sơ và chuyển
            qua lại. Đổi tên hồ sơ chỉ đổi nhãn, không đổi dữ liệu đăng nhập.
          </p>
          <div className="field-row create-profile-row">
            <input
              value={newProfileName}
              onChange={(e) => setNewProfileName(e.target.value)}
              placeholder="Tên hồ sơ mới, vd: Công việc"
              maxLength={60}
              disabled={profileBusy === 'create'}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void addProfile();
                }
              }}
            />
            <button
              type="button"
              className="btn primary"
              disabled={!!profileBusy || !newProfileName.trim()}
              onClick={() => void addProfile()}
            >
              {profileBusy === 'create' ? <Spinner size={13} /> : <Plus size={14} />} Thêm hồ sơ
            </button>
          </div>
          <span className="field-hint">
            Sau khi tạo, gắn hồ sơ vào dự án qua nút “Hồ sơ” trên thanh trên cùng. Ứng dụng không mở cửa sổ trình duyệt
            ngoài; Claude luôn chạy trong WebView2 của ứng dụng.
          </span>
          {profileError && <Notice kind="error">{profileError}</Notice>}
          <div className="profile-toolbar">
            <strong>Hồ sơ ({profiles.length})</strong>
            <select
              value={sort}
              aria-label="Sắp xếp hồ sơ"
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
          <div className="profile-list">
            {sorted.map((profile) => {
              const editing = editingId === profile.id;
              const busy = profileBusy === `rename-${profile.id}` || profileBusy === `delete-${profile.id}`;
              const usedBy = countOf(profile.id);
              const open = expanded.includes(profile.id);
              return (
                <div key={profile.id} className="profile-item">
                  <div className="profile-head">
                    {editing ? (
                      <div className="profile-edit">
                      <div className="field-row">
                        <input
                          autoFocus
                          value={editingName}
                          onChange={(e) => setEditingName(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') void saveRename(profile.id);
                            if (e.key === 'Escape') setEditingId(null);
                          }}
                          maxLength={60}
                          disabled={busy}
                        />
                        <button
                          type="button"
                          className="btn small primary"
                          disabled={busy}
                          onClick={() => void saveRename(profile.id)}
                        >
                          {profileBusy === `rename-${profile.id}` ? <Spinner size={12} /> : <Check size={13} />} Lưu
                        </button>
                        <button type="button" className="icon-btn" onClick={() => setEditingId(null)} title="Hủy">
                          <X size={14} />
                        </button>
                      </div>
                      </div>
                    ) : (
                      <button
                        type="button"
                        className="profile-toggle"
                        aria-expanded={open}
                        onClick={() =>
                          setExpanded((list) => (open ? list.filter((x) => x !== profile.id) : [...list, profile.id]))
                        }
                      >
                        <ChevronRight size={14} className={cx('profile-chevron', open && 'open')} />
                        <UserRound size={15} />
                        <strong>{profile.name}</strong>
                        <small>{usedBy} dự án</small>
                      </button>
                    )}
                  {!editing && (
                    <div className="profile-actions">
                      <button
                        type="button"
                        className="icon-btn"
                        disabled={!!profileBusy}
                        onClick={() => {
                          setEditingId(profile.id);
                          setEditingName(profile.name);
                        }}
                        title="Đổi tên hồ sơ"
                      >
                        <Pencil size={14} />
                      </button>
                      <button
                        type="button"
                        className="icon-btn danger"
                        disabled={!!profileBusy}
                        onClick={() => confirmDelete(profile.id, profile.name)}
                        title="Xóa hồ sơ và dữ liệu WebView2 cục bộ"
                      >
                        {profileBusy === `delete-${profile.id}` ? <Spinner size={13} /> : <Trash2 size={14} />}
                      </button>
                    </div>
                  )}
                  </div>
                  <div className={cx('profile-detail', open && 'open')}>
                    <div>
                      <small>Dùng lần cuối: {profile.id === inUseId ? 'đang dùng' : ago(used[profile.id])}</small>
                      <small>
                        Dữ liệu: <code>{profile.data_dir}</code>
                      </small>
                      <small>
                        Mã: <code>{profile.id}</code> · tạo lúc {formatDateTime(profile.created_at)}
                      </small>
                    </div>
                  </div>
                </div>
              );
            })}
            {profiles.length === 0 && <Notice kind="warn">Chưa có hồ sơ nào. Hãy tạo ít nhất một hồ sơ.</Notice>}
          </div>
        </section>

        <section>
          <h3 className="section-title">
            <ShieldCheck size={15} /> Bảo mật &amp; dữ liệu cục bộ
          </h3>
          <div className="card">
            <ul className="security-list">
              <li>
                <b>Không tự động hóa claude.ai:</b> không bot, không script, không Selenium, không chèn JavaScript vào
                trang Claude. Bạn tự đăng nhập và tự thao tác.
              </li>
              <li>
                <b>Không đọc khóa/phiên:</b> ứng dụng không đọc, không xuất cookie, mật khẩu hay phiên đăng nhập. Dữ
                liệu đăng nhập nằm trong thư mục hồ sơ WebView2 tương ứng.
              </li>
              <li>
                <b>File project sạch bí mật:</b> <code>.claude-project.json</code> chỉ chứa thông tin dự án, tham chiếu hồ
                sơ và link chat; không chứa token hay mật khẩu.
              </li>
              <li>
                <b>Token GitHub:</b> chỉ lưu trong Windows Credential Manager (dịch vụ <code>claude-project-desk</code>),
                không ghi ra file, không truyền qua tham số dòng lệnh hay URL.
              </li>
              <li>
                <b>Ghi file có kiểm soát:</b> mọi thao tác ghi đều chặn đường dẫn thoát thư mục, chặn ghi vào{' '}
                <code>.git</code> và <code>.claude-project.json</code>; ZIP được kiểm tra kích thước, số lượng và đường
                dẫn trước khi giải nén.
              </li>
            </ul>
            <div className="kv">
              <span>Thư mục dữ liệu ứng dụng</span>
              <div className="copy-line">
                <code className="selectable" title={appDataDir}>
                  {appDataDir}
                </code>
                <button
                  type="button"
                  className="icon-btn tiny"
                  onClick={() => {
                    void copyToClipboard(appDataDir)
                      .then(() => toast('success', 'Đã sao chép đường dẫn dữ liệu ứng dụng.'))
                      .catch((err) => toast('error', errorMessage(err)));
                  }}
                  title="Sao chép đường dẫn"
                >
                  <Copy size={12} />
                </button>
              </div>
            </div>
            <div className="kv">
              <span>Phiên bản</span>
              <code>Claude Project Desk v{version}</code>
            </div>
            <Notice kind="info">
              <Info size={14} /> Đăng nhập Google trên claude.ai có thể bị WebView2 nhúng chặn. Nếu gặp lỗi, hãy dùng
              đăng nhập bằng email (xem README).
            </Notice>
          </div>
        </section>
          </>
        )}
      </div>
    </Modal>
  );
}
