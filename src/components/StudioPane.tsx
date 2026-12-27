import type { PointerEvent as ReactPointerEvent } from 'react';
import { Files, GitBranch, Search } from 'lucide-react';
import { selectActiveGit, useDesk } from '../store';
import { cx } from '../utils';
import { BottomDock } from './BottomDock';
import { EditorArea } from './EditorArea';
import { FileTree } from './FileTree';
import { GitPanel } from './GitPanel';
import { SearchPanel } from './SearchPanel';

export function StudioPane() {
  const sidePanel = useDesk((s) => s.sidePanel);
  const setSidePanel = useDesk((s) => s.setSidePanel);
  const bottomOpen = useDesk((s) => s.bottomOpen);
  const bottomHeight = useDesk((s) => s.bottomHeight);
  const setBottomHeight = useDesk((s) => s.setBottomHeight);
  const git = useDesk(selectActiveGit);
  const changeCount = git?.is_repo ? git.files.length : 0;

  const startBottomResize = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const startY = event.clientY;
    const startHeight = bottomHeight;
    const target = event.currentTarget;
    target.setPointerCapture(event.pointerId);
    document.body.classList.add('resizing-v');
    const onMove = (ev: PointerEvent) => {
      setBottomHeight(startHeight - (ev.clientY - startY));
    };
    const onUp = () => {
      document.body.classList.remove('resizing-v');
      target.removeEventListener('pointermove', onMove);
      target.removeEventListener('pointerup', onUp);
      target.removeEventListener('pointercancel', onUp);
    };
    target.addEventListener('pointermove', onMove);
    target.addEventListener('pointerup', onUp);
    target.addEventListener('pointercancel', onUp);
  };

  return (
    <section className="studio-pane" aria-label="Studio">
      <div className="studio-main">
        <aside className="studio-side" aria-label="Bảng công cụ studio">
          <div className="side-tabs" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={sidePanel === 'files'}
              className={cx('side-tab', sidePanel === 'files' && 'active')}
              onClick={() => setSidePanel('files')}
              title="Cây thư mục dự án"
            >
              <Files size={14} /> Tệp
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={sidePanel === 'search'}
              className={cx('side-tab', sidePanel === 'search' && 'active')}
              onClick={() => setSidePanel('search')}
              title="Tìm kiếm trong toàn bộ source (Ctrl+Shift+F)"
            >
              <Search size={14} /> Tìm
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={sidePanel === 'git'}
              className={cx('side-tab', sidePanel === 'git' && 'active')}
              onClick={() => setSidePanel('git')}
              title="Git: trạng thái, commit, nhánh, pull, push"
            >
              <GitBranch size={14} /> Git
              {changeCount > 0 && <span className="badge accent">{changeCount}</span>}
            </button>
          </div>
          <div className="side-body">
            {sidePanel === 'files' && <FileTree />}
            {sidePanel === 'search' && <SearchPanel />}
            {sidePanel === 'git' && <GitPanel />}
          </div>
        </aside>
        <EditorArea />
      </div>
      {bottomOpen && (
        <>
          <div
            className="hsplitter"
            onPointerDown={startBottomResize}
            role="separator"
            aria-orientation="horizontal"
            title="Kéo để thay đổi chiều cao bảng terminal / nhật ký"
          >
            <span className="splitter-grip h" />
          </div>
          <div className="bottom-wrap" style={{ height: bottomHeight }}>
            <BottomDock />
          </div>
        </>
      )}
    </section>
  );
}
