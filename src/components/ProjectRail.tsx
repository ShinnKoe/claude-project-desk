import { useEffect, useRef, useState } from 'react';
import { FolderOpen, FolderPlus, Pin, Plus, Settings, Trash2, UserRound, History } from 'lucide-react';
import { apiSetProjectPinned } from '../api';
import { useDesk } from '../store';
import { cx, errorMessage, hueFromString, initials } from '../utils';
import logo from '../assets/logo-64.png';

export function ProjectRail() {
  const projects = useDesk((s) => s.projects);
  const activeId = useDesk((s) => s.activeProjectId);
  const setActiveProject = useDesk((s) => s.setActiveProject);
  const openModal = useDesk((s) => s.openModal);
  const [addOpen, setAddOpen] = useState(false);
  const [menu, setMenu] = useState<{ x: number; y: number; projectId: string } | null>(null);
  const addRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!addOpen) return;
    const close = (event: PointerEvent) => {
      if (addRef.current && !addRef.current.contains(event.target as Node)) setAddOpen(false);
    };
    window.addEventListener('pointerdown', close);
    return () => window.removeEventListener('pointerdown', close);
  }, [addOpen]);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('pointerdown', close);
    window.addEventListener('blur', close);
    window.addEventListener('resize', close);
    return () => {
      window.removeEventListener('pointerdown', close);
      window.removeEventListener('blur', close);
      window.removeEventListener('resize', close);
    };
  }, [menu]);

  const menuProject = menu ? projects.find((p) => p.id === menu.projectId) ?? null : null;

  return (
    <aside className="rail" aria-label="Danh sách dự án">
      <div className="rail-logo" title="Claude Project Desk">
        <img src={logo} alt="Claude Project Desk" />
      </div>
      <div className="rail-divider" />
      <div className="rail-projects">
        {projects.map((project) => {
          const hue = hueFromString(project.id + project.name);
          const active = project.id === activeId;
          return (
            <button
              key={project.id}
              type="button"
              className={cx('rail-item', active && 'active')}
              onClick={() => void setActiveProject(project.id)}
              onContextMenu={(event) => {
                event.preventDefault();
                setMenu({ x: event.clientX, y: event.clientY, projectId: project.id });
              }}
              title={`${project.name}\n${project.source_path}\nChuột phải để xem thêm`}
            >
              <span
                className="rail-avatar"
                style={{
                  background: `linear-gradient(140deg, hsl(${hue} 55% 42%), hsl(${(hue + 48) % 360} 60% 28%))`,
                }}
              >
                {initials(project.name)}
              </span>
              {project.pinned && (
                <span className="rail-pin" title="Đã ghim">
                  <Pin size={9} />
                </span>
              )}
              <span className="rail-label">{project.name}</span>
            </button>
          );
        })}
      </div>
      {projects.length === 0 && (
        <div className="rail-empty" title="Chưa có dự án nào">
          <FolderOpen size={16} />
        </div>
      )}
      <div className="rail-spacer" />
      <div className="rail-bottom" ref={addRef}>
        <button
          type="button"
          className={cx('rail-action', addOpen && 'active')}
          title="Thêm dự án"
          onClick={() => setAddOpen((v) => !v)}
        >
          <Plus size={18} />
        </button>
        <button
          type="button"
          className="rail-action"
          title="Cài đặt (thư mục tải xuống, hồ sơ Claude)"
          onClick={() => openModal({ kind: 'settings' })}
        >
          <Settings size={17} />
        </button>
        {addOpen && (
          <div className="rail-popover" onPointerDown={(e) => e.stopPropagation()}>
            <button
              type="button"
              onClick={() => {
                setAddOpen(false);
                openModal({ kind: 'newProject' });
              }}
            >
              <FolderPlus size={15} />
              <span>
                <b>Dự án mới</b>
                <small>Tạo thư mục source mới</small>
              </span>
            </button>
            <button
              type="button"
              onClick={() => {
                setAddOpen(false);
                openModal({ kind: 'adoptProject' });
              }}
            >
              <FolderOpen size={15} />
              <span>
                <b>Mở thư mục có sẵn</b>
                <small>Nhận nuôi source đang có trên máy</small>
              </span>
            </button>
            <button
              type="button"
              onClick={() => {
                setAddOpen(false);
                openModal({ kind: 'openProjectFile' });
              }}
            >
              <History size={15} />
              <span>
                <b>Mở từ file project</b>
                <small>Mang dự án từ máy khác sang</small>
              </span>
            </button>
          </div>
        )}
      </div>

      {menu && menuProject && (
        <div
          className="context-menu"
          style={{ left: menu.x, top: menu.y }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <div className="context-title" title={menuProject.source_path}>
            {menuProject.name}
          </div>
          <button
            type="button"
            onClick={() => {
              setMenu(null);
              openModal({ kind: 'renameProject', projectId: menuProject.id });
            }}
          >
            <span className="cm-icon">Aa</span> Đổi tên dự án
          </button>
          <button
            type="button"
            onClick={() => {
              setMenu(null);
              void (async () => {
                try {
                  await apiSetProjectPinned(menuProject.id, !menuProject.pinned);
                  const store = useDesk.getState();
                  await store.refreshBootstrap();
                  store.log(
                    'info',
                    menuProject.pinned
                      ? `Bỏ ghim dự án “${menuProject.name}”.`
                      : `Đã ghim dự án “${menuProject.name}” lên đầu danh sách.`,
                  );
                } catch (error) {
                  useDesk.getState().toast('error', errorMessage(error));
                }
              })();
            }}
          >
            {menuProject.pinned ? 'Bỏ ghim dự án' : 'Ghim dự án lên đầu'}
          </button>
          <button
            type="button"
            onClick={() => {
              setMenu(null);
              void setActiveProject(menuProject.id).then(() =>
                openModal({ kind: 'projectProfiles', projectId: menuProject.id }),
              );
            }}
          >
            <UserRound size={14} /> Hồ sơ Claude của dự án
          </button>
          <button
            type="button"
            onClick={() => {
              setMenu(null);
              void setActiveProject(menuProject.id).then(() =>
                openModal({ kind: 'history', projectId: menuProject.id }),
              );
            }}
          >
            <History size={14} /> Lịch sử tải xuống
          </button>
          <div className="context-sep" />
          <button
            type="button"
            className="danger"
            onClick={() => {
              setMenu(null);
              openModal({ kind: 'removeProject', projectId: menuProject.id });
            }}
          >
            <Trash2 size={14} /> Xóa khỏi danh sách…
          </button>
        </div>
      )}
    </aside>
  );
}
