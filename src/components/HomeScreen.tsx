import { useState } from 'react';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { History, Image as ImageIcon, Pin, Trash2 } from 'lucide-react';
import { apiSetProjectPinned } from '../api';
import { useDesk } from '../store';
import { IconHistory } from '../modals/IconHistory';
import { ProjectIcon, setProjectIcon } from './ProjectIcon';
import { errorMessage, formatDateTime } from '../utils';

type SortKey = 'recent' | 'stale' | 'newest' | 'oldest' | 'az' | 'za';
const SORTS: [SortKey, string][] = [
  ['recent', 'Dùng gần đây'],
  ['stale', 'Lâu chưa dùng'],
  ['newest', 'Mới tạo'],
  ['oldest', 'Tạo lâu nhất'],
  ['az', 'Tên A → Z'],
  ['za', 'Tên Z → A'],
];
const USED_KEY = 'cpd-project-last-used';
const SORT_KEY = 'cpd-project-sort';

function lastUsed(): Record<string, number> {
  try {
    return JSON.parse(localStorage.getItem(USED_KEY) ?? '{}');
  } catch {
    return {};
  }
}

// Ghi mốc mỗi khi mở hoặc rời một dự án.
let previous: string | null = null;
useDesk.subscribe((s) => {
  if (s.activeProjectId === previous) return;
  const used = lastUsed();
  for (const id of [previous, s.activeProjectId]) if (id) used[id] = Date.now();
  previous = s.activeProjectId;
  localStorage.setItem(USED_KEY, JSON.stringify(used));
});

export function HomeScreen() {
  const projects = useDesk((s) => s.projects);
  const setActiveProject = useDesk((s) => s.setActiveProject);
  const openModal = useDesk((s) => s.openModal);
  const toast = useDesk((s) => s.toast);
  const [sort, setSort] = useState<SortKey>(() => (localStorage.getItem(SORT_KEY) as SortKey) || 'recent');
  const [historyId, setHistoryId] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; id: string } | null>(null);

  const used = lastUsed();
  const sorted = [...projects].sort((a, b) => {
    const name = a.name.localeCompare(b.name, 'vi');
    const byUse = (used[b.id] ?? 0) - (used[a.id] ?? 0);
    const byDate = b.created_at.localeCompare(a.created_at);
    const order = { recent: byUse, stale: -byUse, newest: byDate, oldest: -byDate, az: name, za: -name }[sort];
    return Number(b.pinned) - Number(a.pinned) || order || name;
  });
  const target = projects.find((p) => p.id === menu?.id);

  const chooseIcon = async (projectId: string) => {
    try {
      const image = await openDialog({
        multiple: false,
        title: 'Chọn ảnh làm icon dự án',
        filters: [{ name: 'Ảnh', extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
      });
      if (typeof image !== 'string') return;
      await setProjectIcon(projectId, image);
    } catch (error) {
      toast('error', errorMessage(error));
    }
  };

  const togglePin = async (projectId: string, pinned: boolean) => {
    try {
      await apiSetProjectPinned(projectId, pinned);
      await useDesk.getState().refreshBootstrap();
    } catch (error) {
      toast('error', errorMessage(error));
    }
  };

  return (
    <div className="home">
      <div className="home-bar">
        <h2>Dự án ({projects.length})</h2>
        <select
          value={sort}
          aria-label="Sắp xếp dự án"
          onChange={(e) => {
            setSort(e.target.value as SortKey);
            localStorage.setItem(SORT_KEY, e.target.value);
          }}
        >
          {SORTS.map(([key, label]) => (
            <option key={key} value={key}>
              {label}
            </option>
          ))}
        </select>
      </div>
      <div className="home-grid">
        {sorted.map((p) => (
          <button
            type="button"
            key={p.id}
            className="home-card"
            onClick={() => void setActiveProject(p.id)}
            onContextMenu={(e) => {
              e.preventDefault();
              setMenu({ x: e.clientX, y: e.clientY, id: p.id });
            }}
          >
            <ProjectIcon id={p.id} name={p.name} size={48} />
            <span className="home-info">
              <strong>
                {p.pinned && <Pin size={12} color="var(--accent)" />} {p.name}
              </strong>
              <small title={p.source_path}>{p.source_path}</small>
              <small>Tạo: {formatDateTime(p.created_at)}</small>
              <small>Dùng: {used[p.id] ? formatDateTime(new Date(used[p.id]).toISOString()) : 'chưa ghi nhận'}</small>
            </span>
          </button>
        ))}
      </div>
      {historyId && <IconHistory projectId={historyId} onClose={() => setHistoryId(null)} />}
      {menu && target && (
        <div className="ctx-backdrop" onClick={() => setMenu(null)}>
          <div
            className="ctx-menu"
            style={{ left: Math.min(menu.x, window.innerWidth - 220), top: Math.min(menu.y, window.innerHeight - 130) }}
          >
            <button type="button" onClick={() => void chooseIcon(target.id)}>
              <ImageIcon size={14} color="var(--blue)" /> Đặt icon
            </button>
            <button type="button" onClick={() => setHistoryId(target.id)}>
              <History size={14} color="var(--amber)" /> Icon đã dùng
            </button>
            <button type="button" onClick={() => void togglePin(target.id, !target.pinned)}>
              <Pin size={14} color="var(--accent)" /> {target.pinned ? 'Bỏ ghim' : 'Ghim'}
            </button>
            <button type="button" onClick={() => openModal({ kind: 'removeProject', projectId: target.id })}>
              <Trash2 size={14} color="var(--red)" /> Xóa
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
