import { useDesk } from './store';

let busy = false;

/** Ctrl+Shift+S: lưu mọi tab đang sửa dở của dự án đang mở. Không ghi đè file đã đổi trên đĩa. */
export async function saveAll() {
  const desk = useDesk.getState();
  const pid = desk.activeProjectId;
  if (!pid || busy) return;
  const dirty = () => (useDesk.getState().tabsByProject[pid] ?? []).filter((t) => t.content !== t.savedContent);
  const paths = dirty().map((t) => t.path);
  if (!paths.length) {
    desk.toast('info', 'Không có thay đổi nào cần lưu.');
    return;
  }
  busy = true;
  const front = desk.activeFileByProject[pid];
  try {
    for (const path of paths) {
      if (useDesk.getState().activeProjectId !== pid) break;
      await useDesk.getState().saveTab(path);
    }
    // Lưu ảnh đổi định dạng có thể chuyển tab: quay lại tab đang xem nếu còn.
    const tabs = useDesk.getState().tabsByProject[pid] ?? [];
    if (front && tabs.some((t) => t.path === front)) await useDesk.getState().openFile(front);
    const failed = dirty().map((t) => t.path);
    const log = useDesk.getState().log;
    if (failed.length) {
      log('error', `Chưa lưu được: ${failed.join(', ')}`);
      useDesk.getState().toast('error', `Còn ${failed.length} file chưa lưu, xem Nhật ký.`);
    } else {
      useDesk.getState().toast('success', `Đã lưu ${paths.length} file.`);
    }
  } finally {
    busy = false;
  }
}
