import { useState, type FormEvent } from 'react';
import { FolderOpen, FolderPlus, Info, Pencil, Trash2, TriangleAlert } from 'lucide-react';
import {
  apiAdoptProject,
  apiCreateProject,
  apiOpenProjectFile,
  apiRemoveProject,
  apiRenameProject,
  pickFolder,
  pickProjectFile,
} from '../api';
import { useDesk, type ModalState } from '../store';
import { cx, errorMessage } from '../utils';
import { Modal, Notice, Spinner } from '../components/Modal';

function ProfileSelect({
  value,
  onChange,
  disabled,
}: {
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
}) {
  const profiles = useDesk((s) => s.profiles);
  return (
    <select value={value} onChange={(e) => onChange(e.target.value)} disabled={disabled}>
      <option value="">Không gắn hồ sơ (có thể gắn sau)</option>
      {profiles.map((profile) => (
        <option key={profile.id} value={profile.id}>
          {profile.name}
        </option>
      ))}
    </select>
  );
}

export function NewProjectModal({ onClose }: { onClose: () => void }) {
  const profiles = useDesk((s) => s.profiles);
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const setActiveProject = useDesk((s) => s.setActiveProject);
  const toast = useDesk((s) => s.toast);
  const log = useDesk((s) => s.log);
  const [name, setName] = useState('');
  const [parentDir, setParentDir] = useState(() => useDesk.getState().settings.projects_folder ?? '');
  const [profileId, setProfileId] = useState(profiles[0]?.id ?? '');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const pickParent = async () => {
    try {
      const folder = await pickFolder('Chọn thư mục cha cho dự án mới');
      if (folder) setParentDir(folder);
    } catch (err) {
      setError(errorMessage(err));
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    const trimmedName = name.trim();
    if (!trimmedName) {
      setError('Nhập tên dự án.');
      return;
    }
    if (!parentDir.trim()) {
      setError('Chọn thư mục cha để tạo thư mục source cho dự án.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const view = await apiCreateProject(trimmedName, parentDir.trim(), profileId || null);
      await refreshBootstrap();
      await setActiveProject(view.id);
      log('ok', `Đã tạo dự án “${view.name}” tại ${view.source_path}.`);
      toast('success', `Đã tạo dự án “${view.name}”.`);
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title="Dự án mới"
      subtitle="Tạo thư mục source mới kèm file .claude-project.json để mang sang máy khác được."
      icon={<FolderPlus size={18} />}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            Hủy
          </button>
          <button type="submit" form="new-project-form" className="btn primary" disabled={busy}>
            {busy && <Spinner size={13} />} Tạo dự án
          </button>
        </>
      }
    >
      <form id="new-project-form" className="form" onSubmit={(e) => void submit(e)}>
        <label className="field">
          <span className="field-label">Tên dự án</span>
          <input
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="vd: Website bán hàng"
            disabled={busy}
            maxLength={120}
          />
          <span className="field-hint">Ứng dụng tạo thư mục con theo tên này bên trong thư mục cha.</span>
        </label>
        <label className="field">
          <span className="field-label">Thư mục cha</span>
          <div className="field-row">
            <input
              value={parentDir}
              onChange={(e) => setParentDir(e.target.value)}
              placeholder="vd: D:\Projects"
              spellCheck={false}
              disabled={busy}
            />
            <button type="button" className="btn" onClick={() => void pickParent()} disabled={busy}>
              <FolderOpen size={14} /> Chọn…
            </button>
          </div>
          <span className="field-hint">
            Thư mục dự án sẽ là <code>{parentDir.trim() ? `${parentDir.trim()}\\` : '…\\'}{'<tên dự án>'}</code>. Nếu
            thư mục đã tồn tại và có file, ứng dụng sẽ từ chối để không ghi đè.
          </span>
        </label>
        <label className="field">
          <span className="field-label">Hồ sơ Claude ban đầu</span>
          <ProfileSelect value={profileId} onChange={setProfileId} disabled={busy} />
          <span className="field-hint">
            Bạn có thể gắn nhiều hồ sơ cho cùng một dự án và chuyển qua lại để dùng các tài khoản Claude khác nhau.
          </span>
        </label>
        {error && <Notice kind="error">{error}</Notice>}
      </form>
    </Modal>
  );
}

export function AdoptProjectModal({ onClose }: { onClose: () => void }) {
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const setActiveProject = useDesk((s) => s.setActiveProject);
  const toast = useDesk((s) => s.toast);
  const log = useDesk((s) => s.log);
  const [name, setName] = useState('');
  const [folderPath, setFolderPath] = useState('');
  const [profileId, setProfileId] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const pickFolderPath = async () => {
    try {
      const folder = await pickFolder('Chọn thư mục source có sẵn');
      if (folder) {
        setFolderPath(folder);
        if (!name.trim()) {
          const parts = folder.replace(/[\\/]+$/, '').split(/[\\/]/);
          setName(parts[parts.length - 1] || '');
        }
      }
    } catch (err) {
      setError(errorMessage(err));
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    if (!folderPath.trim()) {
      setError('Chọn thư mục source có sẵn trên máy.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const view = await apiAdoptProject(name.trim(), folderPath.trim(), profileId || null);
      await refreshBootstrap();
      await setActiveProject(view.id);
      log('ok', `Đã mở thư mục có sẵn “${view.name}” tại ${view.source_path}.`);
      toast('success', `Đã thêm dự án “${view.name}”.`);
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title="Mở thư mục có sẵn"
      subtitle="Nhận nuôi một thư mục source đang có trên máy. Ứng dụng chỉ thêm .claude-project.json vào thư mục đó."
      icon={<FolderOpen size={18} />}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            Hủy
          </button>
          <button type="submit" form="adopt-project-form" className="btn primary" disabled={busy}>
            {busy && <Spinner size={13} />} Mở dự án
          </button>
        </>
      }
    >
      <form id="adopt-project-form" className="form" onSubmit={(e) => void submit(e)}>
        <label className="field">
          <span className="field-label">Thư mục source</span>
          <div className="field-row">
            <input
              autoFocus
              value={folderPath}
              onChange={(e) => setFolderPath(e.target.value)}
              placeholder="vd: D:\Projects\my-app"
              spellCheck={false}
              disabled={busy}
            />
            <button type="button" className="btn" onClick={() => void pickFolderPath()} disabled={busy}>
              <FolderOpen size={14} /> Chọn…
            </button>
          </div>
          <span className="field-hint">
            Có thể chọn thư mục đã có Git, node_modules… Ứng dụng không xóa gì; file project được loại trừ khỏi Git qua{' '}
            <code>.git/info/exclude</code>.
          </span>
        </label>
        <label className="field">
          <span className="field-label">Tên dự án</span>
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Để trống sẽ dùng tên thư mục"
            disabled={busy}
            maxLength={120}
          />
        </label>
        <label className="field">
          <span className="field-label">Hồ sơ Claude ban đầu</span>
          <ProfileSelect value={profileId} onChange={setProfileId} disabled={busy} />
        </label>
        {error && <Notice kind="error">{error}</Notice>}
      </form>
    </Modal>
  );
}

export function OpenProjectFileModal({ onClose }: { onClose: () => void }) {
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const setActiveProject = useDesk((s) => s.setActiveProject);
  const toast = useDesk((s) => s.toast);
  const log = useDesk((s) => s.log);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const chooseFile = async () => {
    if (busy) return;
    setError(null);
    let filePath: string | null = null;
    try {
      filePath = await pickProjectFile('Chọn file .claude-project.json');
    } catch (err) {
      setError(errorMessage(err));
      return;
    }
    if (!filePath) return;
    setBusy(true);
    try {
      const view = await apiOpenProjectFile(filePath);
      await refreshBootstrap();
      await setActiveProject(view.id);
      log('ok', `Đã mở dự án “${view.name}” từ file ${filePath}.`);
      toast('success', `Đã mở dự án “${view.name}” từ file project.`);
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title="Mở từ file project"
      subtitle="Mang dự án sang máy khác chỉ với file .claude-project.json nằm trong thư mục source."
      icon={<Info size={18} />}
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            Hủy
          </button>
          <button type="button" className="btn primary" onClick={() => void chooseFile()} disabled={busy}>
            {busy ? <Spinner size={13} /> : <FolderOpen size={14} />} Chọn file .claude-project.json…
          </button>
        </>
      }
    >
      <div className="form">
        <Notice kind="info">
          File project chỉ chứa thông tin dự án, danh sách hồ sơ (theo id/tên) và link chat Claude — <b>không chứa</b>{' '}
          token, cookie, mật khẩu hay phiên đăng nhập.
        </Notice>
        <ul className="plain-list">
          <li>Thư mục chứa file project được dùng làm source của dự án.</li>
          <li>
            Hồ sơ Claude chỉ là tham chiếu: hồ sơ chưa có trên máy này sẽ được tạo mới (dữ liệu WebView2 rỗng) để bạn
            tự đăng nhập.
          </li>
          <li>Link chat đã lưu theo từng cặp dự án + hồ sơ sẽ được giữ nguyên trong file.</li>
          <li>
            File project được thêm vào <code>.git/info/exclude</code> (nếu là repo Git) để không bị commit.
          </li>
        </ul>
        {error && <Notice kind="error">{error}</Notice>}
      </div>
    </Modal>
  );
}

export function RenameProjectModal({ modal, onClose }: { modal: ModalState; onClose: () => void }) {
  const project = useDesk((s) => s.projects.find((p) => p.id === modal.projectId) ?? null);
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const toast = useDesk((s) => s.toast);
  const log = useDesk((s) => s.log);
  const [name, setName] = useState(project?.name ?? '');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  if (!project) return null;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    const trimmed = name.trim();
    if (!trimmed) {
      setError('Tên dự án không được để trống.');
      return;
    }
    if (trimmed === project.name) {
      onClose();
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await apiRenameProject(project.id, trimmed);
      await refreshBootstrap();
      log('ok', `Đổi tên dự án “${project.name}” → “${trimmed}”.`);
      toast('success', 'Đã đổi tên dự án.');
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title="Đổi tên dự án"
      icon={<Pencil size={17} />}
      onClose={onClose}
      width={460}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            Hủy
          </button>
          <button type="submit" form="rename-project-form" className="btn primary" disabled={busy}>
            {busy && <Spinner size={13} />} Lưu tên mới
          </button>
        </>
      }
    >
      <form id="rename-project-form" className="form" onSubmit={(e) => void submit(e)}>
        <label className="field">
          <span className="field-label">Tên dự án</span>
          <input autoFocus value={name} onChange={(e) => setName(e.target.value)} disabled={busy} maxLength={120} />
          <span className="field-hint">
            Tên mới được ghi vào thư viện cục bộ và file project. Thư mục source trên đĩa không bị đổi tên.
          </span>
        </label>
        {error && <Notice kind="error">{error}</Notice>}
      </form>
    </Modal>
  );
}

export function RemoveProjectModal({ modal, onClose }: { modal: ModalState; onClose: () => void }) {
  const project = useDesk((s) => s.projects.find((p) => p.id === modal.projectId) ?? null);
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const toast = useDesk((s) => s.toast);
  const log = useDesk((s) => s.log);
  const [deleteSource, setDeleteSource] = useState(false);
  const [confirmName, setConfirmName] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  if (!project) return null;

  const confirmed = !deleteSource || confirmName.trim() === project.name;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy || !confirmed) return;
    setBusy(true);
    setError(null);
    try {
      await apiRemoveProject(project.id, deleteSource, deleteSource ? confirmName.trim() : null);
      await refreshBootstrap();
      await useDesk.getState().refreshDownloads();
      useDesk.setState((state) => {
        const drop = <T,>(map: Record<string, T>): Record<string, T> => {
          const next = { ...map };
          delete next[project.id];
          return next;
        };
        return {
          tabsByProject: drop(state.tabsByProject),
          activeFileByProject: drop(state.activeFileByProject),
          viewModeByProject: drop(state.viewModeByProject),
          gitDiffByProject: drop(state.gitDiffByProject),
          treeByProject: drop(state.treeByProject),
          gitByProject: drop(state.gitByProject),
        };
      });
      log(
        'ok',
        deleteSource
          ? `Đã xóa dự án “${project.name}” và chuyển thư mục source vào Thùng rác.`
          : `Đã xóa dự án “${project.name}” khỏi danh sách (source vẫn giữ nguyên).`,
      );
      toast('success', deleteSource ? 'Đã xóa dự án và chuyển source vào Thùng rác.' : 'Đã xóa dự án khỏi danh sách.');
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title="Xóa dự án khỏi danh sách"
      icon={<Trash2 size={17} />}
      onClose={onClose}
      width={520}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            Hủy
          </button>
          <button
            type="submit"
            form="remove-project-form"
            className={cx('btn', deleteSource ? 'danger' : 'primary')}
            disabled={busy || !confirmed}
          >
            {busy && <Spinner size={13} />}
            {deleteSource ? 'Xóa dự án & source' : 'Xóa khỏi danh sách'}
          </button>
        </>
      }
    >
      <form id="remove-project-form" className="form" onSubmit={(e) => void submit(e)}>
        <div className="remove-summary">
          <strong>{project.name}</strong>
          <code title={project.source_path}>{project.source_path}</code>
        </div>
        <label className="check-card">
          <input
            type="radio"
            name="remove-mode"
            checked={!deleteSource}
            onChange={() => {
              setDeleteSource(false);
              setError(null);
            }}
            disabled={busy}
          />
          <span>
            <b>Chỉ xóa khỏi danh sách</b>
            <small>Thư mục source, file và Git vẫn giữ nguyên trên đĩa. Có thể mở lại sau bằng “Mở thư mục có sẵn”.</small>
          </span>
        </label>
        <label className="check-card danger">
          <input
            type="radio"
            name="remove-mode"
            checked={deleteSource}
            onChange={() => {
              setDeleteSource(true);
              setError(null);
            }}
            disabled={busy}
          />
          <span>
            <b>Xóa dự án và xóa thư mục source</b>
            <small>
              Thư mục source được chuyển vào Thùng rác Windows (có thể khôi phục từ Thùng rác). Thao tác này cần xác
              nhận rõ ràng.
            </small>
          </span>
        </label>
        {deleteSource && (
          <>
            <Notice kind="warn">
              <TriangleAlert size={14} /> Toàn bộ file trong thư mục source sẽ vào Thùng rác. Hãy chắc chắn bạn đã
              commit / sao lưu những gì cần thiết.
            </Notice>
            <label className="field">
              <span className="field-label">
                Gõ chính xác tên dự án “<b>{project.name}</b>” để xác nhận
              </span>
              <input
                autoFocus
                value={confirmName}
                onChange={(e) => setConfirmName(e.target.value)}
                placeholder={project.name}
                disabled={busy}
                spellCheck={false}
              />
            </label>
          </>
        )}
        {error && <Notice kind="error">{error}</Notice>}
      </form>
    </Modal>
  );
}
