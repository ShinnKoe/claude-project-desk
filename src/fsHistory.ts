import { invoke } from '@tauri-apps/api/core';
import { useDesk } from './store';
import { errorMessage } from './utils';

/** Mỗi thao tác là một lần đổi chỗ (xóa = chuyển vào .cpd-trash), nên đảo ngược được. */
type Step = { from: string; to: string };
const stacks = new Map<string, { undo: Step[]; redo: Step[] }>();
let busy = false;

const stack = (id: string) => {
  if (!stacks.has(id)) stacks.set(id, { undo: [], redo: [] });
  return stacks.get(id)!;
};

async function apply(projectId: string, step: Step): Promise<boolean> {
  const desk = useDesk.getState();
  const rel = step.from.replace(/^source\//, '');
  const under = (desk.tabsByProject[projectId] ?? []).filter((t) => t.path === rel || t.path.startsWith(`${rel}/`));
  if (under.some((t) => t.content !== t.savedContent)) {
    desk.toast('warn', 'Có file đang sửa chưa lưu trong mục này. Hãy lưu trước.');
    return false;
  }
  if (busy) return false;
  busy = true;
  try {
    await invoke('fs_move', { projectId, from: step.from, to: step.to });
    under.forEach((t) => useDesk.getState().closeTabNow(t.path));
    await useDesk.getState().refreshTree(projectId);
    await useDesk.getState().refreshGit(projectId);
    return true;
  } catch (error) {
    desk.toast('error', errorMessage(error));
    return false;
  } finally {
    busy = false;
  }
}

async function record(projectId: string, step: Step, message: string) {
  if (!(await apply(projectId, step))) return;
  const s = stack(projectId);
  s.undo.push(step);
  s.redo = [];
  useDesk.getState().toast('success', `${message} Ctrl+Z để hoàn tác.`);
}

export const deletePath = (projectId: string, path: string) =>
  record(projectId, { from: `source/${path}`, to: `.cpd-trash/${Date.now()}/${path}` }, `Đã xóa ${path}.`);

export function movePath(projectId: string, path: string, folder: string) {
  const name = path.split('/').pop()!;
  const to = folder ? `${folder}/${name}` : name;
  if (to === path || folder === path || folder.startsWith(`${path}/`)) return;
  void record(projectId, { from: `source/${path}`, to: `source/${to}` }, `Đã chuyển ${name}.`);
}

export async function undoFs(projectId: string) {
  const s = stack(projectId);
  const step = s.undo[s.undo.length - 1];
  if (step && (await apply(projectId, { from: step.to, to: step.from }))) s.redo.push(s.undo.pop()!);
}

export async function redoFs(projectId: string) {
  const s = stack(projectId);
  const step = s.redo[s.redo.length - 1];
  if (step && (await apply(projectId, step))) s.undo.push(s.redo.pop()!);
}

let clip: { projectId: string; path: string; cut: boolean } | null = null;

export function copyOrCut(projectId: string, path: string, cut: boolean) {
  clip = { projectId, path, cut };
  useDesk.getState().toast('info', `${cut ? 'Đã cắt' : 'Đã copy'} ${path}. Ctrl+V để dán.`);
}

export async function pasteInto(projectId: string, folder: string) {
  if (!clip || clip.projectId !== projectId) return;
  if (clip.cut) {
    movePath(projectId, clip.path, folder);
    clip = null;
    return;
  }
  try {
    const made = await invoke<string>('fs_copy', { projectId, path: clip.path, folder });
    const s = stack(projectId);
    // Hoàn tác bản sao = chuyển nó vào .cpd-trash.
    s.undo.push({ from: `.cpd-trash/${Date.now()}/${made}`, to: `source/${made}` });
    s.redo = [];
    await useDesk.getState().refreshTree(projectId);
    await useDesk.getState().refreshGit(projectId);
    useDesk.getState().toast('success', `Đã dán ${made}. Ctrl+Z để hoàn tác.`);
  } catch (error) {
    useDesk.getState().toast('error', errorMessage(error));
  }
}
