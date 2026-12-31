import { useEffect, useMemo, useState, type ReactNode } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  Copy,
  CornerDownLeft,
  Download,
  Eye,
  FileArchive,
  FileText,
  FolderInput,
  HardDriveDownload,
  History,
  RefreshCw,
  Undo2,
  XCircle,
} from 'lucide-react';
import { copyToClipboard } from '../api';
import { useDesk } from '../store';
import type { DownloadKind, DownloadRecord } from '../types';
import { cx, errorMessage, formatBytes, formatDateTime } from '../utils';
import { undoBackup } from '../undo';
import { Modal, Notice, Spinner } from '../components/Modal';

const KIND_META: Record<DownloadKind, { label: string; icon: ReactNode; cls: string }> = {
  download: { label: 'Claude tải về', icon: <Download size={14} />, cls: 'kind-download' },
  dropped: { label: 'Kéo thả vào app', icon: <FolderInput size={14} />, cls: 'kind-dropped' },
  picked: { label: 'Chọn từ máy', icon: <FileText size={14} />, cls: 'kind-picked' },
};

function isZip(name: string): boolean {
  return name.toLowerCase().endsWith('.zip');
}

export function HistoryModal({
  initialProjectId,
  onClose,
}: {
  initialProjectId?: string;
  onClose: () => void;
}) {
  const downloads = useDesk((s) => s.downloads);
  const projects = useDesk((s) => s.projects);
  const downloadsRoot = useDesk((s) => s.downloadsRootEffective);
  const refreshDownloads = useDesk((s) => s.refreshDownloads);
  const openModal = useDesk((s) => s.openModal);
  const toast = useDesk((s) => s.toast);

  const [projectFilter, setProjectFilter] = useState<string>(initialProjectId ?? useDesk.getState().activeProjectId ?? 'all');
  const [typeFilter, setTypeFilter] = useState<'all' | 'review' | 'applied' | 'failed'>('all');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void refreshDownloads();
  }, [refreshDownloads]);

  const sorted = useMemo(
    () =>
      [...downloads].sort((a, b) => {
        const ta = Date.parse(b.completed_at ?? b.created_at);
        const tb = Date.parse(a.completed_at ?? a.created_at);
        return (Number.isNaN(ta) ? 0 : ta) - (Number.isNaN(tb) ? 0 : tb);
      }),
    [downloads],
  );

  const projectIdsInHistory = useMemo(() => new Set(sorted.map((d) => d.project_id)), [sorted]);

  const projectOptions = useMemo(() => {
    const list: { id: string; name: string }[] = [];
    for (const p of projects) if (projectIdsInHistory.has(p.id)) list.push({ id: p.id, name: p.name });
    for (const d of sorted) {
      if (!list.some((p) => p.id === d.project_id)) list.push({ id: d.project_id, name: `${d.project_name} (đã xóa khỏi danh sách)` });
    }
    return list;
  }, [projects, sorted, projectIdsInHistory]);

  const counts = useMemo(() => {
    let review = 0;
    let applied = 0;
    let failed = 0;
    for (const d of sorted) {
      if (d.status === 'failed') failed += 1;
      else if (d.status === 'completed' && d.applied_at) applied += 1;
      else if (d.status === 'completed') review += 1;
    }
    return { review, applied, failed, total: sorted.length };
  }, [sorted]);

  const visible = useMemo(() => {
    return sorted.filter((d) => {
      if (projectFilter !== 'all' && d.project_id !== projectFilter) return false;
      if (typeFilter === 'review') return d.status === 'completed' && !d.applied_at;
      if (typeFilter === 'applied') return d.status === 'completed' && !!d.applied_at;
      if (typeFilter === 'failed') return d.status === 'failed';
      return true;
    });
  }, [sorted, projectFilter, typeFilter]);

  const openReview = (record: DownloadRecord) => {
    openModal({ kind: 'review', projectId: record.project_id, downloadId: record.id });
  };

  const handleUndo = async (record: DownloadRecord) => {
    if (!record.last_backup_id || busyId) return;
    setBusyId(record.id);
    setError(null);
    try {
      await undoBackup(record.project_id, record.last_backup_id);
    } finally {
      setBusyId(null);
    }
  };

  const copyPath = async (path: string) => {
    try {
      await copyToClipboard(path);
      toast('success', 'Đã sao chép đường dẫn file.');
    } catch (err) {
      toast('error', errorMessage(err));
    }
  };

  const filterBtn = (key: typeof typeFilter, label: string, count: number) => (
    <button
      type="button"
      className={cx('seg-btn', typeFilter === key && 'active')}
      onClick={() => setTypeFilter(key)}
    >
      {label} <span className="badge">{count}</span>
    </button>
  );

  return (
    <Modal
      title="Lịch sử áp dụng"
      subtitle="File Claude tải về, file kéo thả và file đã chọn — xem lại, áp dụng hoặc hoàn tác bất cứ lúc nào."
      icon={<History size={18} />}
      onClose={onClose}
      width={920}
      className="history-modal"
      footer={
        <>
          <span className="footer-note">
            Thư mục lưu: <code title={downloadsRoot}>{downloadsRoot}</code>
          </span>
          <button type="button" className="btn primary" onClick={onClose}>
            Đóng
          </button>
        </>
      }
    >
      <div className="stack">
        <div className="history-toolbar">
          <div className="history-filters">
            <select
              value={projectFilter}
              onChange={(e) => setProjectFilter(e.target.value)}
              title="Lọc theo dự án"
              aria-label="Lọc theo dự án"
            >
              <option value="all">Tất cả dự án ({counts.total})</option>
              {projectOptions.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
            <div className="seg-group">
              {filterBtn('all', 'Tất cả', counts.total)}
              {filterBtn('review', 'Chờ xem lại', counts.review)}
              {filterBtn('applied', 'Đã áp dụng', counts.applied)}
              {filterBtn('failed', 'Thất bại', counts.failed)}
            </div>
          </div>
          <button
            type="button"
            className="btn small"
            onClick={() => void refreshDownloads()}
            title="Làm mới lịch sử tải xuống"
          >
            <RefreshCw size={13} /> Làm mới
          </button>
        </div>

        {error && <Notice kind="error">{error}</Notice>}

        {visible.length === 0 && (
          <div className="history-empty">
            <HardDriveDownload size={30} />
            <h3>{sorted.length === 0 ? 'Chưa có file nào trong lịch sử' : 'Không có file nào khớp bộ lọc'}</h3>
            {sorted.length === 0 ? (
              <>
                <p>
                  Khi Claude tạo file và bạn bấm tải về trong khung Claude bên phải, file sẽ được lưu <b>tự động</b>{' '}
                  (không hiện hộp thoại Save) vào thư mục riêng của dự án và xuất hiện ở đây để xem lại trước khi ghi
                  vào source.
                </p>
                <p>
                  Bạn cũng có thể <b>kéo thả</b> file ZIP hoặc file rời từ Windows vào cửa sổ ứng dụng để xem lại &amp;
                  áp dụng.
                </p>
              </>
            ) : (
              <p>Hãy đổi bộ lọc dự án hoặc trạng thái ở phía trên.</p>
            )}
          </div>
        )}

        {visible.length > 0 && (
          <div className="history-list">
            {visible.map((record) => {
              const kind = KIND_META[record.kind] ?? KIND_META.download;
              const completed = record.status === 'completed';
              const applied = completed && !!record.applied_at;
              const failed = record.status === 'failed';
              const pending = record.status === 'pending';
              const busy = busyId === record.id;
              const projectExists = projects.some((p) => p.id === record.project_id);
              return (
                <article key={record.id} className={cx('history-item', applied && 'applied', failed && 'failed')}>
                  <div className={cx('history-icon', kind.cls)} title={kind.label}>
                    {isZip(record.original_name) ? <FileArchive size={18} /> : <FileText size={18} />}
                  </div>
                  <div className="history-main">
                    <div className="history-name-line">
                      <strong title={record.original_name}>{record.original_name}</strong>
                      {isZip(record.original_name) && <span className="badge">ZIP</span>}
                      <span className={cx('badge', applied ? 'ok' : failed ? 'danger' : pending ? 'warn' : 'accent')}>
                        {applied ? (
                          <>
                            <CheckCircle2 size={11} /> Đã áp dụng
                          </>
                        ) : failed ? (
                          <>
                            <XCircle size={11} /> Thất bại
                          </>
                        ) : pending ? (
                          <>
                            <Clock size={11} /> Đang tải…
                          </>
                        ) : (
                          <>
                            <CornerDownLeft size={11} /> Chờ xem lại
                          </>
                        )}
                      </span>
                    </div>
                    <div className="history-meta">
                      <span title={`Mã dự án: ${record.project_id}`}>
                        Dự án: <b>{record.project_name}</b>
                        {!projectExists ? ' (không còn trong danh sách)' : ''}
                      </span>
                      <span className={cx('history-kind', kind.cls)}>
                        {kind.icon} {kind.label}
                      </span>
                      <span>{formatBytes(record.size)}</span>
                      <span title={formatDateTime(record.created_at)}>
                        Tải lúc {formatDateTime(record.completed_at ?? record.created_at)}
                      </span>
                      {applied && record.applied_at && <span>Áp dụng lúc {formatDateTime(record.applied_at)}</span>}
                    </div>
                    <div className="history-path" title={record.stored_path}>
                      {record.stored_path}
                    </div>
                    {failed && record.error && (
                      <div className="history-error">
                        <AlertTriangle size={13} /> {record.error}
                      </div>
                    )}
                    {applied && record.last_backup_id && (
                      <div className="history-backup">
                        Bản sao lưu trước khi ghi: <code>{record.last_backup_id}</code>
                      </div>
                    )}
                  </div>
                  <div className="history-actions">
                    {completed && (
                      <button
                        type="button"
                        className="btn small primary"
                        onClick={() => openReview(record)}
                        title="Mở màn hình xem lại từng thay đổi trước khi ghi vào source"
                      >
                        <Eye size={13} /> {applied ? 'Xem lại' : 'Xem lại & áp dụng'}
                      </button>
                    )}
                    {applied && record.last_backup_id && (
                      <button
                        type="button"
                        className="btn small"
                        disabled={busy}
                        onClick={() => void handleUndo(record)}
                        title="Hoàn tác lần áp dụng này: khôi phục file cũ và xóa các file mới đã thêm"
                      >
                        {busy ? <Spinner size={12} /> : <Undo2 size={13} />} Hoàn tác
                      </button>
                    )}
                    {pending && (
                      <span className="history-wait">
                        <Spinner size={12} /> Đang tải
                      </span>
                    )}
                    <button
                      type="button"
                      className="icon-btn tiny"
                      onClick={() => void copyPath(record.stored_path)}
                      title="Sao chép đường dẫn file trên đĩa"
                    >
                      <Copy size={12} />
                    </button>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </div>
    </Modal>
  );
}
