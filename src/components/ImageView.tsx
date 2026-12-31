import { useEffect, useRef, useState } from 'react';
import { Copy, Redo2, Repeat, Scaling, Undo2 } from 'lucide-react';
import { Modal } from './Modal';
import * as img from '../imageDoc';
import { useDesk } from '../store';
import { errorMessage, formatBytes } from '../utils';

const FORMATS = ['png', 'jpg', 'webp', 'bmp', 'ico'];
const ICO_SIZES = [16, 32, 48, 64, 128, 256];

export function ImageView({ pid, path }: { pid: string; path: string }) {
  const [, setTick] = useState(0);
  const [zoom, setZoom] = useState<number | null>(null);
  const [offset, setOffset] = useState({ x: 0, y: 0 });
  const [natural, setNatural] = useState({ w: 0, h: 0 });
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [dialog, setDialog] = useState<'convert' | 'resize' | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const toast = useDesk((s) => s.toast);

  useEffect(() => img.subscribe(() => setTick((t) => t + 1)), []);
  useEffect(() => {
    setZoom(null);
    setOffset({ x: 0, y: 0 });
    void img.loadDoc(pid, path).catch((e) => toast('error', errorMessage(e)));
    box.current?.focus();
  }, [pid, path, toast]);

  const doc = img.getDoc(pid, path);
  if (!doc) return <div className="editor-placeholder">Đang mở ảnh…</div>;
  const bytes = Math.round((doc.now.url.length - doc.now.url.indexOf(',') - 1) * 0.75);

  const copy = async () => {
    if (doc.now !== doc.saved && !(await img.saveImage(pid, path))) return;
    await img.copyFile(pid, doc.now.ext === img.extOf(path) ? path : img.withExt(path, doc.now.ext));
  };
  const scaleBy = (factor: number) => {
    const fit = box.current ? Math.min(1, box.current.clientWidth / natural.w, box.current.clientHeight / natural.h) : 1;
    setZoom((z) => Math.min(32, Math.max(0.05, (z ?? fit) * factor)));
  };

  return (
    <div className="image-view">
      <div
        ref={box}
        className="image-stage"
        tabIndex={0}
        onKeyDown={(e) => {
          const k = e.key.toLowerCase();
          if (!e.ctrlKey) return;
          if (k === 'c') void copy();
          else if (k === 's') void img.saveImage(pid, path);
          else if (k === 'z' && !e.shiftKey) img.undo(pid, path);
          else if (k === 'y' || k === 'z') img.redo(pid, path);
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
        onWheel={(e) => scaleBy(e.deltaY < 0 ? 1.2 : 1 / 1.2)}
        onMouseDown={(e) => {
          box.current?.focus();
          if (e.button !== 0) return;
          const start = { x: e.clientX - offset.x, y: e.clientY - offset.y };
          const move = (m: MouseEvent) => setOffset({ x: m.clientX - start.x, y: m.clientY - start.y });
          const up = () => {
            window.removeEventListener('mousemove', move);
            window.removeEventListener('mouseup', up);
          };
          window.addEventListener('mousemove', move);
          window.addEventListener('mouseup', up);
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu({ x: e.clientX, y: e.clientY });
        }}
      >
        <img
          src={doc.now.url}
          alt={path}
          draggable={false}
          onLoad={(e) => setNatural({ w: e.currentTarget.naturalWidth, h: e.currentTarget.naturalHeight })}
          style={{
            transform: `translate(${offset.x}px, ${offset.y}px)`,
            ...(zoom === null ? { maxWidth: '100%', maxHeight: '100%' } : { width: natural.w * zoom, maxWidth: 'none' }),
          }}
        />
      </div>
      <div className="image-bar">
        <span>
          {natural.w}×{natural.h} · {formatBytes(bytes)} · {doc.now.ext.toUpperCase()}
          {doc.now !== doc.saved && ' · chưa lưu (Ctrl+S)'}
        </span>
        <button type="button" className="btn small ghost" onClick={() => (setZoom(null), setOffset({ x: 0, y: 0 }))}>
          Vừa khung
        </button>
        <button type="button" className="btn small ghost" onClick={() => setZoom(1)}>
          100%
        </button>
      </div>
      {menu && (
        <div className="ctx-backdrop" onClick={() => setMenu(null)}>
          <div
            className="ctx-menu"
            style={{ left: Math.min(menu.x, window.innerWidth - 230), top: Math.min(menu.y, window.innerHeight - 180) }}
          >
            <button type="button" onClick={() => setDialog('convert')}>
              <Repeat size={14} color="var(--accent)" /> Chuyển đổi định dạng
            </button>
            <button type="button" onClick={() => setDialog('resize')}>
              <Scaling size={14} color="var(--blue)" /> Đổi kích thước
            </button>
            <button type="button" onClick={() => void copy()}>
              <Copy size={14} color="var(--cyan)" /> Copy file (Ctrl+C)
            </button>
            <button type="button" disabled={!doc.past.length} onClick={() => img.undo(pid, path)}>
              <Undo2 size={14} /> Undo (Ctrl+Z)
            </button>
            <button type="button" disabled={!doc.future.length} onClick={() => img.redo(pid, path)}>
              <Redo2 size={14} /> Redo (Ctrl+Y)
            </button>
          </div>
        </div>
      )}
      {dialog && <ImageDialog mode={dialog} pid={pid} path={path} natural={natural} onClose={() => setDialog(null)} />}
    </div>
  );
}

function ImageDialog(props: {
  mode: 'convert' | 'resize';
  pid: string;
  path: string;
  natural: { w: number; h: number };
  onClose: () => void;
}) {
  const { mode, pid, path, natural, onClose } = props;
  const doc = img.getDoc(pid, path)!;
  const svg = doc.now.ext === 'svg';
  const current = FORMATS.includes(doc.now.ext) ? doc.now.ext : 'png';
  const [ext, setExt] = useState(current);
  const [width, setWidth] = useState(natural.w);
  const [height, setHeight] = useState(natural.h);
  const [locked, setLocked] = useState(true);
  const [quality, setQuality] = useState(0.9);
  const [background, setBackground] = useState('#ffffff');
  const [sizes, setSizes] = useState([16, 32, 48, 256]);
  // SVG không được thay thế bằng ảnh điểm, nên luôn tạo bản mới.
  const [duplicate, setDuplicate] = useState(svg);
  const [name, setName] = useState('');
  const output = mode === 'convert' ? ext : current;
  const base = path.split('/').pop()!.replace(/\.[^.]+$/, '');
  const suggested = mode === 'resize' ? `${base}_${width}x${height}` : `${base}_copy`;

  const apply = async () => {
    const desk = useDesk.getState();
    try {
      const version = await img.render(doc.now.url, { ext: output, width, height, quality, background, sizes });
      if (duplicate) {
        const stem = (name.trim() || suggested).replace(/\.[^.]+$/, '');
        if (/[\\/]/.test(stem)) throw new Error('Tên file không được chứa dấu / hoặc \\.');
        const target = `${path.slice(0, path.lastIndexOf('/') + 1)}${stem}.${output}`;
        await img.write(pid, target, version.url, false, null);
        await desk.refreshTree(pid);
        desk.toast('success', `Đã tạo ${target}.`);
      } else {
        img.edit(pid, path, version);
      }
      onClose();
    } catch (error) {
      desk.toast('error', errorMessage(error));
    }
  };

  return (
    <Modal
      title={mode === 'convert' ? 'Chuyển đổi định dạng' : 'Đổi kích thước'}
      subtitle="Thay ảnh gốc khi bạn lưu (Ctrl+S), bản cũ được backup."
      onClose={onClose}
      width={420}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Hủy
          </button>
          <button type="button" className="btn primary" onClick={() => void apply()}>
            {duplicate ? 'Tạo bản mới' : 'Áp dụng'}
          </button>
        </>
      }
    >
      <div className="image-form">
        {mode === 'convert' ? (
          <>
            <label>
              Định dạng
              <select value={ext} onChange={(e) => setExt(e.target.value)}>
                {FORMATS.map((f) => (
                  <option key={f} value={f}>
                    {f.toUpperCase()}
                  </option>
                ))}
              </select>
            </label>
            {(ext === 'jpg' || ext === 'webp') && (
              <label>
                Chất lượng {Math.round(quality * 100)}%
                <input type="range" min={0.1} max={1} step={0.05} value={quality} onChange={(e) => setQuality(+e.target.value)} />
              </label>
            )}
            {(ext === 'jpg' || ext === 'bmp') && (
              <label>
                Màu nền
                <input type="color" value={background} onChange={(e) => setBackground(e.target.value)} />
              </label>
            )}
            {ext === 'ico' && (
              <div className="image-sizes">
                {ICO_SIZES.map((size) => (
                  <label key={size}>
                    <input
                      type="checkbox"
                      checked={sizes.includes(size)}
                      onChange={() => setSizes((l) => (l.includes(size) ? l.filter((s) => s !== size) : [...l, size]))}
                    />
                    {size}
                  </label>
                ))}
              </div>
            )}
          </>
        ) : (
          <>
            <label>
              Rộng
              <input
                type="number"
                min={1}
                value={width}
                onChange={(e) => {
                  setWidth(+e.target.value);
                  if (locked) setHeight(Math.round((+e.target.value * natural.h) / natural.w));
                }}
              />
            </label>
            <label>
              Cao
              <input
                type="number"
                min={1}
                value={height}
                onChange={(e) => {
                  setHeight(+e.target.value);
                  if (locked) setWidth(Math.round((+e.target.value * natural.w) / natural.h));
                }}
              />
            </label>
            <label>
              <input type="checkbox" checked={locked} onChange={(e) => setLocked(e.target.checked)} /> Khóa tỉ lệ
            </label>
            <div className="image-sizes">
              {[25, 50, 200].map((percent) => (
                <button
                  key={percent}
                  type="button"
                  className="btn small"
                  onClick={() => (setWidth(Math.round((natural.w * percent) / 100)), setHeight(Math.round((natural.h * percent) / 100)))}
                >
                  {percent}%
                </button>
              ))}
              {[64, 128, 256, 512].map((size) => (
                <button
                  key={size}
                  type="button"
                  className="btn small"
                  onClick={() => {
                    setWidth(size);
                    setHeight(locked ? Math.round((size * natural.h) / natural.w) : size);
                  }}
                >
                  {size}px
                </button>
              ))}
            </div>
          </>
        )}
        <label>
          <input type="checkbox" checked={duplicate} disabled={svg} onChange={(e) => setDuplicate(e.target.checked)} /> Nhân bản
          (giữ ảnh gốc)
        </label>
        {duplicate && <input value={name} placeholder={suggested} onChange={(e) => setName(e.target.value)} spellCheck={false} />}
      </div>
    </Modal>
  );
}
