import { useEffect, useState } from 'react';
import { AlertTriangle } from 'lucide-react';
import { useDesk } from '../store';
import { cx, errorMessage } from '../utils';
import { Modal, Notice, Spinner } from '../components/Modal';

export function ConfirmDialog() {
  const confirm = useDesk((s) => s.confirm);
  const askConfirm = useDesk((s) => s.askConfirm);
  const toast = useDesk((s) => s.toast);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setBusy(false);
    setError(null);
  }, [confirm]);

  if (!confirm) return null;

  const close = () => {
    if (busy) return;
    setError(null);
    askConfirm(null);
  };

  const run = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await confirm.onConfirm();
      askConfirm(null);
    } catch (err) {
      const message = errorMessage(err);
      setError(message);
      toast('error', message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title={confirm.title}
      icon={<AlertTriangle size={18} />}
      onClose={close}
      width={480}
      className={cx('confirm-dialog', confirm.danger && 'danger')}
      footer={
        <>
          <button type="button" className="btn" onClick={close} disabled={busy}>
            Hủy
          </button>
          <button
            type="button"
            className={cx('btn', confirm.danger ? 'danger' : 'primary')}
            onClick={() => void run()}
            disabled={busy}
          >
            {busy && <Spinner size={13} />} {confirm.confirmLabel || 'Xác nhận'}
          </button>
        </>
      }
    >
      <p className="confirm-message">{confirm.message}</p>
      {error && <Notice kind="error">{error}</Notice>}
    </Modal>
  );
}
