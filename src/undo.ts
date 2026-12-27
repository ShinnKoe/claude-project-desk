import * as api from './api';
import { useDesk } from './store';
import { errorMessage, stripConflictPrefix } from './utils';

/**
 * Hoàn tác một lần áp dụng file (theo backup_id) cho dự án.
 * Nếu file đích đã bị sửa sau khi áp dụng, backend trả lỗi "CONFLICT: ..." — khi đó
 * hỏi xác nhận rõ ràng trước khi gọi lại với force = true.
 */
export async function undoBackup(projectId: string, backupId: string, force = false): Promise<boolean> {
  const store = useDesk.getState();
  try {
    const result = await api.apiUndoApply(projectId, backupId, force);
    const restored = result.restored.length;
    const removed = result.removed.length;
    useDesk.getState().log(
      'ok',
      `Đã hoàn tác lần áp dụng ${result.backup_id}: khôi phục ${restored} file, xóa ${removed} file mới thêm.`,
    );
    useDesk.getState().toast('success', `Đã hoàn tác: khôi phục ${restored} file, xóa ${removed} file đã thêm.`);
    await useDesk.getState().refreshDownloads();
    await useDesk.getState().refreshTree(projectId);
    await useDesk.getState().refreshGit(projectId);
    if (useDesk.getState().activeProjectId === projectId) useDesk.getState().refreshActiveFile();
    return true;
  } catch (error) {
    const message = errorMessage(error);
    if (message.startsWith('CONFLICT:') && !force) {
      store.askConfirm({
        title: 'File đã thay đổi sau khi áp dụng',
        message: `${stripConflictPrefix(message)}\n\nBạn vẫn muốn hoàn tác và ghi đè các thay đổi đó?`,
        confirmLabel: 'Vẫn hoàn tác (ghi đè)',
        danger: true,
        onConfirm: async () => {
          await undoBackup(projectId, backupId, true);
        },
      });
      return false;
    }
    const text = stripConflictPrefix(message);
    useDesk.getState().log('error', `Hoàn tác thất bại: ${text}`);
    useDesk.getState().toast('error', text);
    return false;
  }
}
