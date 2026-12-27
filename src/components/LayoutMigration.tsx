import { useEffect, useState } from 'react';
import { FolderInput } from 'lucide-react';
import { apiLayoutMigrate, apiLayoutPending } from '../api';
import { useDesk } from '../store';
import { errorMessage } from '../utils';
import { Modal, Notice, Spinner } from './Modal';

const postponed = new Set<string>();

export function LayoutMigration() {
  const ready = useDesk((s) => s.ready);
  const ids = useDesk((s) => s.projects.map((p) => p.id).join(','));
  const pending = useDesk((s) => s.layoutPending);
  const [busy, setBusy] = useState(false);
  const [errors, setErrors] = useState<string[]>([]);

  useEffect(() => {
    if (!ready) return;
    void apiLayoutPending()
      .then((list) => useDesk.setState({ layoutPending: list.filter((p) => !postponed.has(p.id)) }))
      .catch((err) => useDesk.getState().toast('error', errorMessage(err)));
  }, [ready, ids]);

  if (!pending.length) return null;

  const later = () => {
    pending.forEach((p) => postponed.add(p.id));
    useDesk.setState({ layoutPending: [] });
  };

  const run = async (targets: typeof pending, moveFiles: boolean) => {
    const dirty = Object.values(useDesk.getState().tabsByProject)
      .flat()
      .some((t) => t.content !== t.savedContent);
    if (dirty) {
      setErrors(['Còn file đang sửa chưa lưu. Bấm “Để sau”, lưu file rồi mở lại app.']);
      return;
    }
    setBusy(true);
    const failed: string[] = [];
    for (const project of targets) {
      try {
        await apiLayoutMigrate(project.id, moveFiles);
      } catch (err) {
        failed.push(`${project.name}: ${errorMessage(err)}`);
      }
    }
    // Tải lại giao diện để cây file, Git và Terminal nhận đường dẫn mới.
    if (!failed.length) window.location.reload();
    setErrors(failed);
    setBusy(false);
  };

  const toMove = pending.filter((p) => !p.ambiguous);

  return (
    <Modal
      title="Chuyển sang cấu trúc dự án mới"
      subtitle="Mã nguồn sẽ nằm trong thư mục source/. Git và chat gốc được giữ nguyên."
      icon={<FolderInput size={18} />}
      onClose={busy ? () => {} : later}
      width={640}
      footer={
        <>
          <button type="button" className="btn" disabled={busy} onClick={later}>
            Để sau
          </button>
          {toMove.length > 0 && (
            <button type="button" className="btn primary" disabled={busy} onClick={() => void run(toMove, true)}>
              {busy && <Spinner size={13} />} Chuyển {toMove.length} dự án
            </button>
          )}
        </>
      }
    >
      <div className="stack">
        <Notice kind="warn">
          Hãy đóng các phần mềm đang mở những thư mục này. Phần mềm khác trỏ tới đường dẫn cũ sẽ cần trỏ lại.
        </Notice>
        {errors.map((message) => (
          <Notice key={message} kind="error">
            {message}
          </Notice>
        ))}
        {pending.map((p) => (
          <div key={p.id}>
            <strong>{p.name}</strong>
            <div className="field-hint" style={{ wordBreak: 'break-all' }}>
              {p.path}
            </div>
            {p.ambiguous && (
              <div className="row-actions">
                <span className="field-hint">Thư mục này trông như đã đúng cấu trúc:</span>
                <button type="button" className="btn small primary" disabled={busy} onClick={() => void run([p], false)}>
                  Đúng rồi, giữ nguyên
                </button>
                <button type="button" className="btn small" disabled={busy} onClick={() => void run([p], true)}>
                  Đó là mã nguồn, chuyển vào source/
                </button>
              </div>
            )}
          </div>
        ))}
      </div>
    </Modal>
  );
}
