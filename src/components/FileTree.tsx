import { useMemo, useState, type FormEvent } from 'react';
import {
  ChevronDown,
  ChevronRight,
  File,
  FileArchive,
  FileCode2,
  FileCog,
  FileImage,
  FileJson,
  FilePlus,
  FileText,
  FileType,
  Hammer,
  ImagePlus,
  Eraser,
  Copy,
  Download,
  FolderOpen,
  Trash2,
  Link as LinkIcon,
  SquarePen,
  Folder,
  FolderPlus,
  RefreshCw,
  Search,
  X,
} from 'lucide-react';
import { apiCreateEntry, copyToClipboard } from '../api';
import { invoke } from '@tauri-apps/api/core';
import { isRunnable, runBuild } from '../build';
import { ReleaseList } from './ReleaseList';
import { setProjectIcon } from './ProjectIcon';
import { copyOrCut, deletePath, movePath, pasteInto, redoFs, undoFs } from '../fsHistory';
import { startTreeDrag } from '../treeDrag';
import { useDesk } from '../store';
import type { FileNode } from '../types';
import { cx, errorMessage, extName, baseName } from '../utils';
import { Spinner } from './Modal';

const CODE_EXTS = new Set(['ts', 'tsx', 'js', 'jsx', 'mjs', 'cjs', 'rs', 'py', 'go', 'java', 'kt', 'c', 'h', 'cpp', 'cs', 'php', 'rb', 'sh', 'ps1', 'sql']);
const IMAGE_EXTS = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'ico', 'svg', 'avif']);
const ARCHIVE_EXTS = new Set(['zip', 'rar', '7z', 'tar', 'gz', 'tgz', 'xz']);
const CONFIG_EXTS = new Set(['toml', 'yml', 'yaml', 'ini', 'env', 'lock', 'bat', 'cmd']);
const TEXT_EXTS = new Set(['txt', 'md', 'mdx', 'rst', 'log', 'csv', 'xml', 'html', 'htm', 'css', 'scss', 'less', 'vue']);

function iconForFile(name: string) {
  const lower = name.toLowerCase();
  if (lower === 'dockerfile') return { icon: <FileCog size={14} />, cls: 'ico-cyan' };
  if (lower.startsWith('.git')) return { icon: <FileCog size={14} />, cls: 'ico-orange' };
  const ext = extName(name);
  if (ext === 'json' || ext === 'jsonc') return { icon: <FileJson size={14} />, cls: 'ico-amber' };
  if (IMAGE_EXTS.has(ext)) return { icon: <FileImage size={14} />, cls: 'ico-violet' };
  if (ARCHIVE_EXTS.has(ext)) return { icon: <FileArchive size={14} />, cls: 'ico-amber' };
  if (CODE_EXTS.has(ext)) {
    const cls =
      ext === 'ts' || ext === 'tsx' || ext === 'js' || ext === 'jsx'
        ? 'ico-blue'
        : ext === 'rs'
          ? 'ico-orange'
          : ext === 'py'
            ? 'ico-green'
            : 'ico-cyan';
    return { icon: <FileCode2 size={14} />, cls };
  }
  if (CONFIG_EXTS.has(ext)) return { icon: <FileCog size={14} />, cls: 'ico-slate' };
  if (TEXT_EXTS.has(ext)) return { icon: <FileType size={14} />, cls: 'ico-sky' };
  if (ext === '') return { icon: <FileText size={14} />, cls: 'ico-slate' };
  return { icon: <File size={14} />, cls: 'ico-slate' };
}

function filterNodes(nodes: FileNode[], query: string): FileNode[] {
  const q = query.trim().toLowerCase();
  if (!q) return nodes;
  const out: FileNode[] = [];
  for (const node of nodes) {
    if (node.is_dir) {
      const children = filterNodes(node.children, query);
      if (children.length > 0 || node.name.toLowerCase().includes(q)) {
        out.push({ ...node, children });
      }
    } else if (node.name.toLowerCase().includes(q) || node.path.toLowerCase().includes(q)) {
      out.push(node);
    }
  }
  return out;
}

function countNodes(nodes: FileNode[]): number {
  let total = 0;
  for (const node of nodes) total += node.is_dir ? countNodes(node.children) : 1;
  return total;
}

export function FileTree() {
  const projectId = useDesk((s) => s.activeProjectId);
  const tree = useDesk((s) => (s.activeProjectId ? s.treeByProject[s.activeProjectId] ?? null : null));
  const loading = useDesk((s) => (s.activeProjectId ? !!s.treeLoading[s.activeProjectId] : false));
  const tabs = useDesk((s) => (s.activeProjectId ? s.tabsByProject[s.activeProjectId] : undefined));
  const activeFile = useDesk((s) => (s.activeProjectId ? s.activeFileByProject[s.activeProjectId] ?? null : null));
  const refreshTree = useDesk((s) => s.refreshTree);
  const openFile = useDesk((s) => s.openFile);
  const toast = useDesk((s) => s.toast);
  const askConfirm = useDesk((s) => s.askConfirm);
  const [zipping, setZipping] = useState(false);
  const log = useDesk((s) => s.log);

  const [menu, setMenu] = useState<{ x: number; y: number; path: string } | null>(null);
  const [filter, setFilter] = useState('');
  const [dirMenu, setDirMenu] = useState<{ x: number; y: number; path: string } | null>(null);
  const [releaseView, setReleaseView] = useState(false);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [creating, setCreating] = useState<'file' | 'dir' | null>(null);
  const [newPath, setNewPath] = useState('');
  const [createError, setCreateError] = useState<string | null>(null);
  const [creatingBusy, setCreatingBusy] = useState(false);

  const dirtyPaths = useMemo(() => {
    const set = new Set<string>();
    for (const tab of tabs ?? []) {
      if (!tab.loading && !tab.error && tab.content !== tab.savedContent) set.add(tab.path);
    }
    return set;
  }, [tabs]);

  const filtered = useMemo(() => filterNodes(tree?.nodes ?? [], filter), [tree, filter]);
  const filtering = filter.trim().length > 0;
  const fileCount = useMemo(() => countNodes(tree?.nodes ?? []), [tree]);

  if (!projectId) return null;

  const run = async (command: string, args: object, done: string) => {
    try {
      const result = await invoke<string | null>(command, { projectId, ...args });
      toast('success', result ? `${done} ${result}` : done);
    } catch (error) {
      toast('error', errorMessage(error));
    }
  };
  const fileAction = (path: string, action: string, done: string) =>
    run('source_file_action', { path, action }, done);

  const viewSwitch = (
    <div className="view-switch">
      <button type="button" className={cx(!releaseView && 'active')} onClick={() => setReleaseView(false)}>
        Tệp
      </button>
      <button type="button" className={cx(releaseView && 'active')} onClick={() => setReleaseView(true)}>
        Release
      </button>
    </div>
  );
  if (releaseView) {
    return (
      <div className="file-tree">
        {viewSwitch}
        <ReleaseList projectId={projectId} />
      </div>
    );
  }

  const toggle = (path: string) => setExpanded((prev) => ({ ...prev, [path]: !prev[path] }));
  const expand = (paths: string[]) =>
    setExpanded((prev) => {
      const next = { ...prev };
      for (const p of paths) next[p] = true;
      return next;
    });

  const resetCreate = () => {
    setCreating(null);
    setNewPath('');
    setCreateError(null);
  };

  const submitCreate = async (event?: FormEvent) => {
    event?.preventDefault();
    if (!creating || creatingBusy) return;
    const raw = newPath.trim();
    if (!raw) {
      setCreateError('Nhập đường dẫn tương đối, ví dụ: src/new-file.ts');
      return;
    }
    const normalized = raw.replace(/\\/g, '/').replace(/^\/+|\/+$/g, '');
    setCreatingBusy(true);
    setCreateError(null);
    try {
      const isDir = creating === 'dir';
      await apiCreateEntry(projectId, normalized, isDir);
      const parts = normalized.split('/');
      const ancestors: string[] = [];
      for (let i = 1; i < parts.length; i += 1) ancestors.push(parts.slice(0, i).join('/'));
      if (isDir) ancestors.push(normalized);
      expand(ancestors);
      await refreshTree(projectId);
      log('ok', `Đã tạo ${isDir ? 'thư mục' : 'file'} ${normalized}.`);
      resetCreate();
      if (!isDir) void openFile(normalized);
    } catch (error) {
      const message = errorMessage(error);
      setCreateError(message);
      toast('error', message);
    } finally {
      setCreatingBusy(false);
    }
  };

  const renderNodes = (nodes: FileNode[], depth: number) => {
    if (nodes.length === 0) {
      return <div className="tree-empty">Không có mục phù hợp.</div>;
    }
    return nodes.map((node) => {
      const isOpen = filtering || (expanded[node.path] ?? depth === 0);
      if (node.is_dir) {
        return (
          <div key={node.path} className="tree-branch">
            <button
              type="button"
              className="tree-row dir"
              data-path={node.path}
              data-dir="1"
              style={{ paddingLeft: 8 + depth * 12 }}
              onClick={() => toggle(node.path)}
              title={node.path}
            >
              <span className="tree-caret">
                {isOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
              </span>
              <span className={cx('tree-ico', isOpen ? 'ico-folder-open' : 'ico-folder')}>
                {isOpen ? <FolderOpen size={14} /> : <Folder size={14} />}
              </span>
              <span className="tree-name">{node.name}</span>
              {isOpen && node.children.length > 0 && (
                <span className="tree-count">{node.children.length}</span>
              )}
            </button>
            {isOpen && <div className="tree-children">{renderNodes(node.children, depth + 1)}</div>}
          </div>
        );
      }
      const visual = iconForFile(node.name);
      const active = activeFile === node.path;
      return (
        <button
          key={node.path}
          type="button"
          className={cx('tree-row file', active && 'active')}
          data-path={node.path}
          style={{ paddingLeft: 8 + depth * 12 + 17 }}
          onClick={() => void openFile(node.path)}
          onContextMenu={(e) => {
            e.preventDefault();
            setMenu({ x: e.clientX, y: e.clientY, path: node.path });
          }}
          title={`${node.path}${dirtyPaths.has(node.path) ? ' (chưa lưu)' : ''}`}
        >
          <span className={cx('tree-ico', visual.cls)}>{visual.icon}</span>
          <span className="tree-name">{node.name}</span>
          {dirtyPaths.has(node.path) && <span className="tree-dirty" title="Chưa lưu" />}
        </button>
      );
    });
  };

  return (
    <div className="file-tree">
      {viewSwitch}
      {menu && (
        <div className="ctx-backdrop" onClick={() => setMenu(null)} onContextMenu={(e) => (e.preventDefault(), setMenu(null))}>
          <div
            className="ctx-menu"
            style={{ left: Math.min(menu.x, window.innerWidth - 220), top: Math.min(menu.y, window.innerHeight - 330) }}
          >
            {isRunnable(menu.path) && projectId && (
              <button type="button" onClick={() => void runBuild(projectId, menu.path)}>
                <Hammer size={14} color="var(--accent)" /> Run build
              </button>
            )}
            {isRunnable(menu.path) && projectId && (
              <button
                type="button"
                onClick={() =>
                  askConfirm({
                    title: 'Build sạch?',
                    message: 'Xóa toàn bộ build/ gồm cả node_modules, target. Sau đó chọn Run build để build lại từ đầu.',
                    confirmLabel: 'Xóa build/',
                    danger: true,
                    onConfirm: () => run('build_clean', {}, 'Đã xóa build/.'),
                  })
                }
              >
                <Eraser size={14} /> Build sạch
              </button>
            )}
            {/\.(png|jpe?g|webp)$/i.test(menu.path) && projectId && (
              <button
                type="button"
                onClick={() => {
                  const root = useDesk.getState().projects.find((p) => p.id === projectId)?.source_path;
                  void setProjectIcon(projectId, `${root}\\${menu.path.replace(/\//g, '\\')}`)
                    .then(() => toast('success', 'Đã đặt làm icon dự án.'))
                    .catch((error) => toast('error', errorMessage(error)));
                }}
              >
                <ImagePlus size={14} color="var(--blue)" /> Dùng làm icon dự án
              </button>
            )}
            <button type="button" onClick={() => void openFile(menu.path)}>
              <SquarePen size={14} color="var(--blue)" /> Mở / Sửa
            </button>
            <button
              type="button"
              onClick={() =>
                void copyToClipboard(menu.path).then(() => toast('success', 'Đã sao chép đường dẫn.'))
              }
            >
              <LinkIcon size={14} color="var(--cyan)" /> Copy đường dẫn
            </button>
            <button type="button" onClick={() => void fileAction(menu.path, 'reveal', 'Đã mở vị trí.')}>
              <FolderOpen size={14} color="var(--amber)" /> Mở vị trí
            </button>
            <button type="button" onClick={() => void fileAction(menu.path, 'copy', 'Đã copy file.')}>
              <Copy size={14} color="var(--blue)" /> Copy file
            </button>
            <button type="button" onClick={() => void fileAction(menu.path, 'download', 'Đã chép vào Downloads.')}>
              <Download size={14} color="var(--blue)" /> Chép vào Downloads
            </button>
            <button type="button" onClick={() => projectId && void deletePath(projectId, menu.path)}>
              <Trash2 size={14} color="var(--red)" /> Xóa (Del)
            </button>
          </div>
        </div>
      )}
      <div className="tree-toolbar">
        <div className="tree-filter">
          <Search size={13} />
          <input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="Lọc theo tên file…"
            aria-label="Lọc file theo tên"
          />
          {filter && (
            <button type="button" className="bare-btn" onClick={() => setFilter('')} title="Xóa bộ lọc">
              <X size={12} />
            </button>
          )}
        </div>
        <button
          type="button"
          className="icon-btn"
          title="Tạo file mới trong dự án"
          onClick={() => {
            setCreating('file');
            setNewPath('');
            setCreateError(null);
          }}
        >
          <FilePlus size={15} />
        </button>
        <button
          type="button"
          className="icon-btn"
          title="Tạo thư mục mới trong dự án"
          onClick={() => {
            setCreating('dir');
            setNewPath('');
            setCreateError(null);
          }}
        >
          <FolderPlus size={15} />
        </button>
        <button
          type="button"
          className="icon-btn"
          title="Tải lại cây thư mục"
          onClick={() => void refreshTree(projectId)}
        >
          <RefreshCw size={14} className={loading ? 'spin' : undefined} />
        </button>
        <button
          type="button"
          className="icon-btn"
          disabled={zipping}
          title={zipping ? 'Đang nén…' : 'Copy source (zip vào clipboard, bỏ .git, cache, .env)'}
          onClick={() => {
            setZipping(true);
            void run('copy_source', {}, 'Đã copy, bấm Ctrl+V để dán:').finally(() => setZipping(false));
          }}
        >
          {zipping ? <Spinner size={14} /> : <FileArchive size={14} color="var(--amber)" />}
        </button>
      </div>

      {creating && (
        <form className="tree-create" onSubmit={(e) => void submitCreate(e)}>
          <div className="tree-create-label">
            {creating === 'file' ? 'File mới (đường dẫn tương đối)' : 'Thư mục mới (đường dẫn tương đối)'}
          </div>
          <div className="tree-create-row">
            <input
              autoFocus
              value={newPath}
              onChange={(e) => setNewPath(e.target.value)}
              placeholder={creating === 'file' ? 'vd: src/components/Button.tsx' : 'vd: src/assets'}
              spellCheck={false}
              onKeyDown={(e) => {
                if (e.key === 'Escape') resetCreate();
              }}
            />
            <button type="submit" className="btn primary small" disabled={creatingBusy}>
              {creatingBusy ? <Spinner size={12} /> : 'Tạo'}
            </button>
            <button type="button" className="icon-btn" onClick={resetCreate} title="Hủy">
              <X size={14} />
            </button>
          </div>
          {createError && <div className="inline-error">{createError}</div>}
        </form>
      )}

      <div
        className="tree-scroll"
        tabIndex={0}
        onKeyDown={(e) => {
          if (!projectId) return;
          const key = e.key.toLowerCase();
          const row = (e.target as HTMLElement).closest<HTMLElement>('[data-path]');
          if (key === 'delete' && row) void deletePath(projectId, row.dataset.path!);
          else if (e.ctrlKey && (key === 'c' || key === 'x') && row) copyOrCut(projectId, row.dataset.path!, key === 'x');
          else if (e.ctrlKey && key === 'v') {
            const path = row?.dataset.path ?? '';
            void pasteInto(projectId, row?.dataset.dir ? path : path.split('/').slice(0, -1).join('/'));
          }
          else if (e.ctrlKey && key === 'z' && !e.shiftKey) void undoFs(projectId);
          else if (e.ctrlKey && (key === 'y' || (key === 'z' && e.shiftKey))) void redoFs(projectId);
          else return;
          e.preventDefault();
        }}
        onContextMenu={(e) => {
          const row = (e.target as HTMLElement).closest<HTMLElement>('[data-dir]');
          if (!row) return;
          e.preventDefault();
          setDirMenu({ x: e.clientX, y: e.clientY, path: row.dataset.path! });
        }}
        onMouseDown={(e) => {
          const source = (e.target as HTMLElement).closest<HTMLElement>('[data-path]')?.dataset.path;
          if (e.button !== 0 || !source || !projectId) return;
          startTreeDrag(e, source, (folder) => movePath(projectId, source, folder));
        }}
      >
        {dirMenu && (
          <div className="ctx-backdrop" onClick={() => setDirMenu(null)}>
            <div
              className="ctx-menu"
              style={{ left: Math.min(dirMenu.x, window.innerWidth - 220), top: Math.min(dirMenu.y, window.innerHeight - 90) }}
            >
              <button type="button" onClick={() => void copyToClipboard(dirMenu.path)}>
                <LinkIcon size={14} color="var(--cyan)" /> Copy đường dẫn
              </button>
              <button type="button" onClick={() => projectId && void deletePath(projectId, dirMenu.path)}>
                <Trash2 size={14} color="var(--red)" /> Xóa (Del)
              </button>
            </div>
          </div>
        )}
        {!tree && loading && (
          <div className="side-loading">
            <Spinner /> Đang đọc cây thư mục…
          </div>
        )}
        {!tree && !loading && (
          <div className="tree-empty">Chưa đọc được cây thư mục.</div>
        )}
        {tree && (
          <>
            {renderNodes(filtered, 0)}
            {filtered.length === 0 && filtering && (
              <div className="tree-empty">Không có file nào khớp “{filter}”.</div>
            )}
            {tree.truncated && (
              <div className="tree-note">
                Cây thư mục quá lớn đã được rút gọn. Hãy lọc theo tên hoặc dùng Tìm kiếm.
              </div>
            )}
          </>
        )}
      </div>
      <div className="tree-footer">
        <span>
          {fileCount} file{tree?.truncated ? '+' : ''}
        </span>
        <span className="tree-root-name" title={baseName(filter[0] ?? '')}>
          {tabs && tabs.length > 0 ? `${tabs.length} tab đang mở` : 'Chưa mở file'}
        </span>
      </div>
    </div>
  );
}
