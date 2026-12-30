import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { useDesk } from './store';
import { errorMessage } from './utils';

export const isRunnable = (path: string) => /(\.(bat|cmd|ps1|py|sh)|(^|\/)package\.json)$/i.test(path);

const key = (projectId: string) => `cpd-build-command:${projectId}`;
let queue: string[] = [];
let timer: number | null = null;
/** Các dòng báo lỗi của lần build đang chạy, để tóm tắt sang Nhật ký hoạt động. */
let errors: string[] = [];

function flush() {
  timer = null;
  const lines = queue;
  queue = [];
  useDesk.setState((s) => ({ buildLogs: [...s.buildLogs, ...lines].slice(-100) }));
}

void listen<{ line: string }>('build://line', (event) => {
  // eslint-disable-next-line no-control-regex
  const line = event.payload.line.replace(/\x1b\[[0-9;?]*[a-zA-Z]/g, '');
  queue.push(line);
  if (/\berror\b|\bfailed\b|lỗi|không (chạy|chép|tìm) được/i.test(line)) errors = [...errors, line].slice(-40);
  if (timer === null) timer = window.setTimeout(flush, 150);
});

void listen<{ projectId: string; code: number }>('build://done', (event) => {
  flush();
  const { code } = event.payload;
  const { projectId } = event.payload;
  useDesk.setState((s) => ({
    buildRunning: s.buildRunning.filter((id) => id !== projectId),
    buildInfo: {
      ...s.buildInfo,
      [projectId]: { start: s.buildInfo[projectId]?.start ?? Date.now(), end: Date.now(), ok: code === 0 },
    },
  }));
  const desk = useDesk.getState();
  if (code === 0) {
    desk.log('ok', 'Build thành công.');
  } else {
    // Chỉ lấy các dòng báo lỗi; không khớp dòng nào mới lấy vài dòng cuối.
    const detail = errors.length ? errors : desk.buildLogs.slice(-15);
    desk.log('error', [`Build thất bại (mã ${code}).`, ...detail].join('\n'));
  }
  errors = [];
});

export const lastBuildFile = (projectId: string) => localStorage.getItem(key(projectId));

/** Không truyền file = chạy lại file đã Run build gần nhất. */
export async function runBuild(projectId: string, file?: string) {
  const desk = useDesk.getState();
  const command = file ?? localStorage.getItem(key(projectId));
  if (!command) {
    desk.toast('info', 'Chuột phải vào file build rồi chọn “Run build”. Nút Build sẽ chạy lại file gần nhất.');
    return;
  }
  if ((desk.tabsByProject[projectId] ?? []).some((t) => t.content !== t.savedContent)) {
    desk.toast('warn', 'Còn file chưa lưu. Hãy lưu trước khi build.');
    return;
  }
  desk.toggleBottom(true, 'build');
  errors = [];
  useDesk.setState({ buildLogs: [] });
  useDesk.setState((s) => ({
    buildRunning: [...s.buildRunning, projectId],
    buildInfo: { ...s.buildInfo, [projectId]: { start: Date.now() } },
  }));
  try {
    await invoke('build_start', { projectId, file: command });
    localStorage.setItem(key(projectId), command); // nút Build luôn chạy lại file vừa chạy
  } catch (error) {
    useDesk.setState((s) => ({ buildRunning: s.buildRunning.filter((id) => id !== projectId) }));
    desk.log('error', errorMessage(error));
    desk.toast('error', errorMessage(error));
  }
}

export const stopBuild = (projectId: string) =>
  invoke('build_stop', { projectId }).catch((error) => useDesk.getState().toast('error', errorMessage(error)));
