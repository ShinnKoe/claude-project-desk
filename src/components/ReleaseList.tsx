import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ChevronDown, ChevronRight, Folder, FolderOpen, Package, RefreshCw, Trash2 } from 'lucide-react';
import { useDesk } from '../store';
import { errorMessage } from '../utils';

export function ReleaseList({ projectId }: { projectId: string }) {
  const [files, setFiles] = useState<{ path: string; size: number }[]>([]);
  /** Thư mục người dùng đã bấm mở/đóng; mặc định chỉ mở bản mới nhất. */
  const [toggled, setToggled] = useState<Record<string, boolean>>({});
  const running = useDesk((s) => s.buildRunning.includes(projectId));
  const askConfirm = useDesk((s) => s.askConfirm);
  const toast = useDesk((s) => s.toast);

  const load = useCallback(() => {
    void invoke<{ path: string; size: number }[]>('release_list', { projectId })
      .then(setFiles)
      .catch((e) => toast('error', errorMessage(e)));
  }, [projectId, toast]);

  useEffect(load, [load, running]);

  const act = async (path: string, action: 'open' | 'reveal' | 'delete') => {
    try {
      await invoke('release_action', { projectId, path, action });
      if (action === 'delete') load();
    } catch (e) {
      toast('error', errorMessage(e));
    }
  };

  const open = (path: string) =>
    /\.(exe|msi|bat|cmd|ps1|py|sh|jar)$/i.test(path)
      ? askConfirm({ title: 'Chạy file này?', message: path, confirmLabel: 'Chạy', danger: false, onConfirm: () => act(path, 'open') })
      : void act(path, 'open');

  return (
    <div className="release-list">
      <button type="button" className="btn small" onClick={load}>
        <RefreshCw size={13} /> Tải lại
      </button>
      {!files.length && <div className="tree-empty">Chưa có sản phẩm. Hãy chạy Build.</div>}
      {[...new Set(files.map((f) => f.path.split('/')[0]))].map((folder, index) => {
        const open_ = toggled[folder] ?? index === 0;
        return (
          <div key={folder}>
            <div className="release-head">
            <button
              type="button"
              className="release-folder"
              onClick={() => setToggled((t) => ({ ...t, [folder]: !open_ }))}
            >
              {open_ ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
              {open_ ? <FolderOpen size={14} color="var(--amber)" /> : <Folder size={14} color="var(--amber)" />}
              <span>{folder}</span>
            </button>
            <button
              type="button"
              className="icon-btn tiny"
              title="Xóa cả thư mục vào Thùng rác"
              onClick={() =>
                askConfirm({
                  title: 'Xóa cả bản release?',
                  message: `${folder} và mọi sản phẩm bên trong sẽ vào Thùng rác.`,
                  confirmLabel: 'Xóa',
                  danger: true,
                  onConfirm: () => act(folder, 'delete'),
                })
              }
            >
              <Trash2 size={13} color="var(--red)" />
            </button>
            </div>
            {open_ &&
              files
                .filter((f) => f.path.startsWith(`${folder}/`))
                .map((f) => (
        <div key={f.path} className="release-row">
          <button type="button" className="release-name" onClick={() => open(f.path)}>
            <Package size={20} color="var(--accent)" />
            <span>
              {f.path.slice(f.path.indexOf('/') + 1)}
              <small>{(f.size / 1048576).toFixed(2)} MB</small>
            </span>
          </button>
          <button type="button" className="icon-btn tiny" title="Mở vị trí" onClick={() => void act(f.path, 'reveal')}>
            <FolderOpen size={13} color="var(--amber)" />
          </button>
          <button
            type="button"
            className="icon-btn tiny"
            title="Xóa vào Thùng rác"
            onClick={() =>
              askConfirm({
                title: 'Xóa sản phẩm?',
                message: f.path,
                confirmLabel: 'Xóa',
                danger: true,
                onConfirm: () => act(f.path, 'delete'),
              })
            }
          >
            <Trash2 size={13} color="var(--red)" />
          </button>
        </div>
                ))}
          </div>
        );
      })}
    </div>
  );
}
