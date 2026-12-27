import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { useDesk } from './store';
import { errorMessage } from './utils';

export const isRunnable = (path: string) => /(\.(bat|cmd|ps1|py|sh)|(^|\/)package\.json)$/i.test(path);

const key = (projectId: string) => `cpd-build-command:${projectId}`;
let queue: string[] = [];
let timer: number | null = null;
let seq = 1_000_000_000;

function flush() {
  timer = null;
  const at = new Date().toISOString();
  const lines = queue.map((line) => ({ id: ++seq, at, kind: 'info' as const, message: `│ ${line}` }));
  queue = [];
  useDesk.setState((s) => ({ logs: [...s.logs, ...lines].slice(-3000) }));
}

void listen<{ line: string }>('build://line', (event) => {
  // eslint-disable-next-line no-control-regex
  queue.push(event.payload.line.replace(/\x1b\[[0-9;?]*[a-zA-Z]/g, ''));
  if (timer === null) timer = window.setTimeout(flush, 150);
});

void listen<{ projectId: string; code: number }>('build://done', (event) => {
  flush();
  const { code } = event.payload;
  useDesk.setState((s) => ({ buildRunning: s.buildRunning.filter((id) => id !== event.payload.projectId) }));
  useDesk.getState().log(code === 0 ? 'ok' : 'error', code === 0 ? 'Build thành công.' : `Build thất bại (mã ${code}).`);
});

/** Không truyền file = chạy lệnh mặc định. Lần chạy đầu tiên được nhớ làm mặc định. */
export async function runBuild(projectId: string, file?: string) {
  const desk = useDesk.getState();
  const command = file ?? localStorage.getItem(key(projectId));
  if (!command) {
    desk.toast('info', 'Chuột phải vào file build rồi chọn “Run build”. Lần đầu sẽ được nhớ cho nút Build.');
    return;
  }
  if ((desk.tabsByProject[projectId] ?? []).some((t) => t.content !== t.savedContent)) {
    desk.toast('warn', 'Còn file chưa lưu. Hãy lưu trước khi build.');
    return;
  }
  desk.toggleBottom(true, 'log');
  useDesk.setState((s) => ({ buildRunning: [...s.buildRunning, projectId] }));
  try {
    await invoke('build_start', { projectId, file: command });
    if (!localStorage.getItem(key(projectId))) localStorage.setItem(key(projectId), command);
  } catch (error) {
    useDesk.setState((s) => ({ buildRunning: s.buildRunning.filter((id) => id !== projectId) }));
    desk.log('error', errorMessage(error));
    desk.toast('error', errorMessage(error));
  }
}

export const stopBuild = (projectId: string) =>
  invoke('build_stop', { projectId }).catch((error) => useDesk.getState().toast('error', errorMessage(error)));
