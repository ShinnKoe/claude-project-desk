import { AlertTriangle, CheckCircle2, Info, X, XCircle } from 'lucide-react';
import { useDesk } from '../store';
import { cx } from '../utils';

export function Toasts() {
  const toasts = useDesk((s) => s.toasts);
  const dismiss = useDesk((s) => s.dismissToast);
  if (toasts.length === 0) return null;
  return (
    <div className="toasts" aria-live="polite">
      {/* chỉ hiện thông báo mới nhất để không tràn khỏi thanh tiêu đề */}
      {toasts.slice(-1).map((toast) => (
        <div key={toast.id} className={cx('toast', toast.kind)}>
          <span className="toast-icon">
            {toast.kind === 'success' && <CheckCircle2 size={16} />}
            {toast.kind === 'error' && <XCircle size={16} />}
            {toast.kind === 'warn' && <AlertTriangle size={16} />}
            {toast.kind === 'info' && <Info size={16} />}
          </span>
          <span className="toast-message" title={toast.message}>{toast.message}</span>
          <button type="button" className="toast-close" onClick={() => dismiss(toast.id)} title="Đóng">
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}
