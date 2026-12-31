/** Trạng thái ảnh đang mở: các bước sửa (undo/redo) và bản đã lưu trên đĩa. */
import { invoke } from '@tauri-apps/api/core';
import { useDesk } from './store';
import { errorMessage } from './utils';

export const isRaster = (path: string) => /\.(png|jpe?g|webp|gif|bmp|ico)$/i.test(path);
export const extOf = (path: string) => path.slice(path.lastIndexOf('.') + 1).toLowerCase();
export const withExt = (path: string, ext: string) => `${path.slice(0, path.lastIndexOf('.'))}.${ext}`;
const MIME: Record<string, string> = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp',
  gif: 'image/gif', bmp: 'image/bmp', ico: 'image/x-icon', svg: 'image/svg+xml',
};

export interface Version { url: string; ext: string }
export interface Doc { past: Version[]; now: Version; future: Version[]; saved: Version }
const docs = new Map<string, Doc>();
const listeners = new Set<() => void>();
const key = (pid: string, path: string) => `${pid}\n${path}`;
const emit = () => listeners.forEach((f) => f());
export const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => void listeners.delete(f);
};
export const getDoc = (pid: string, path: string) => docs.get(key(pid, path));
export const dropDoc = (pid: string, path: string) => {
  docs.delete(key(pid, path));
  emit();
};

export async function loadDoc(pid: string, path: string) {
  if (getDoc(pid, path)) return;
  const data = await invoke<string>('read_image', { projectId: pid, path });
  const version = { url: `data:${MIME[extOf(path)]};base64,${data}`, ext: extOf(path) };
  docs.set(key(pid, path), { past: [], now: version, future: [], saved: version });
  emit();
}

/** Đánh dấu tab chưa lưu để các lớp bảo vệ sẵn có (đóng tab, build…) áp dụng cho ảnh. */
function update(pid: string, path: string, doc: Doc) {
  docs.set(key(pid, path), doc);
  if (extOf(path) !== 'svg') {
    useDesk.setState((s) => ({
      tabsByProject: {
        ...s.tabsByProject,
        [pid]: (s.tabsByProject[pid] ?? []).map((t) =>
          t.path === path ? { ...t, content: doc.now === doc.saved ? '' : 'đã sửa' } : t,
        ),
      },
    }));
  }
  emit();
}

export function edit(pid: string, path: string, next: Version) {
  const doc = getDoc(pid, path);
  if (doc) update(pid, path, { ...doc, past: [...doc.past, doc.now].slice(-20), now: next, future: [] });
}
export function undo(pid: string, path: string) {
  const doc = getDoc(pid, path);
  const last = doc?.past[doc.past.length - 1];
  if (doc && last) update(pid, path, { ...doc, past: doc.past.slice(0, -1), now: last, future: [doc.now, ...doc.future] });
}
export function redo(pid: string, path: string) {
  const doc = getDoc(pid, path);
  const next = doc?.future[0];
  if (doc && next) update(pid, path, { ...doc, past: [...doc.past, doc.now], now: next, future: doc.future.slice(1) });
}

export const write = (pid: string, path: string, url: string, overwrite: boolean, remove: string | null) =>
  invoke('write_image', { projectId: pid, path, data: url.slice(url.indexOf(',') + 1), overwrite, remove });

/** Lưu (Ctrl+S): thay ảnh gốc, bản cũ được backup. Đổi định dạng thì đổi luôn đuôi file. */
export async function saveImage(pid: string, path: string) {
  const doc = getDoc(pid, path);
  const desk = useDesk.getState();
  if (!doc || doc.now === doc.saved) return true;
  const changed = doc.now.ext !== extOf(path);
  const target = changed ? withExt(path, doc.now.ext) : path;
  try {
    await write(pid, target, doc.now.url, !changed, changed ? path : null);
    update(pid, path, { ...doc, saved: doc.now });
    if (changed) {
      docs.set(key(pid, target), getDoc(pid, path)!);
      docs.delete(key(pid, path));
      desk.closeTabNow(path);
      await desk.openFile(target);
    }
    await desk.refreshTree(pid);
    await desk.refreshGit(pid);
    desk.toast('success', `Đã lưu ${target}. Bản cũ nằm trong .cpd-backup.`);
    return true;
  } catch (error) {
    desk.toast('error', errorMessage(error));
    return false;
  }
}

export async function copyFile(pid: string, path: string) {
  try {
    await invoke('source_file_action', { projectId: pid, path, action: 'copy' });
    useDesk.getState().toast('success', `Đã copy file ${path.split('/').pop()}.`);
  } catch (error) {
    useDesk.getState().toast('error', errorMessage(error));
  }
}

const loadImage = (url: string) =>
  new Promise<HTMLImageElement>((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error('Không đọc được ảnh.'));
    image.src = url;
  });

function draw(image: HTMLImageElement, width: number, height: number, background: string | null) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext('2d')!;
  context.imageSmoothingQuality = 'high';
  if (background) {
    context.fillStyle = background;
    context.fillRect(0, 0, width, height);
  }
  context.drawImage(image, 0, 0, width, height);
  return canvas;
}

const toUrl = (bytes: Uint8Array, mime: string) => {
  let text = '';
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return `data:${mime};base64,${btoa(text)}`;
};

function bmp(canvas: HTMLCanvasElement) {
  const { width, height } = canvas;
  const rgba = canvas.getContext('2d')!.getImageData(0, 0, width, height).data;
  const row = Math.ceil((width * 3) / 4) * 4;
  const out = new Uint8Array(54 + row * height);
  const view = new DataView(out.buffer);
  out.set([0x42, 0x4d]);
  view.setUint32(2, out.length, true);
  view.setUint32(10, 54, true);
  view.setUint32(14, 40, true);
  view.setInt32(18, width, true);
  view.setInt32(22, height, true);
  view.setUint16(26, 1, true);
  view.setUint16(28, 24, true);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const from = ((height - 1 - y) * width + x) * 4;
      out.set([rgba[from + 2], rgba[from + 1], rgba[from]], 54 + y * row + x * 3);
    }
  }
  return toUrl(out, MIME.bmp);
}

/** ICO chứa các ảnh PNG, mỗi cỡ một ảnh. */
function ico(image: HTMLImageElement, sizes: number[]) {
  const parts = sizes.map((size) => {
    const data = atob(draw(image, size, size, null).toDataURL('image/png').split(',')[1]);
    return { size, bytes: Uint8Array.from(data, (c) => c.charCodeAt(0)) };
  });
  const head = 6 + parts.length * 16;
  const out = new Uint8Array(head + parts.reduce((n, p) => n + p.bytes.length, 0));
  const view = new DataView(out.buffer);
  view.setUint16(2, 1, true);
  view.setUint16(4, parts.length, true);
  let offset = head;
  parts.forEach((part, i) => {
    const at = 6 + i * 16;
    out[at] = out[at + 1] = part.size % 256;
    view.setUint16(at + 4, 1, true);
    view.setUint16(at + 6, 32, true);
    view.setUint32(at + 8, part.bytes.length, true);
    view.setUint32(at + 12, offset, true);
    out.set(part.bytes, offset);
    offset += part.bytes.length;
  });
  return toUrl(out, MIME.ico);
}

export interface Options {
  ext: string;
  width: number;
  height: number;
  quality: number;
  background: string;
  sizes: number[];
}

export async function render(source: string, o: Options): Promise<Version> {
  const image = await loadImage(source);
  if (o.ext === 'ico') {
    if (!o.sizes.length) throw new Error('Chọn ít nhất một cỡ cho ICO.');
    return { url: ico(image, o.sizes), ext: 'ico' };
  }
  if (!(o.width >= 1 && o.height >= 1 && o.width * o.height <= 40_000_000)) throw new Error('Kích thước không hợp lệ.');
  const opaque = o.ext === 'jpg' || o.ext === 'jpeg' || o.ext === 'bmp';
  const canvas = draw(image, Math.round(o.width), Math.round(o.height), opaque ? o.background : null);
  const url = o.ext === 'bmp' ? bmp(canvas) : canvas.toDataURL(MIME[o.ext], o.quality);
  return { url, ext: o.ext };
}
