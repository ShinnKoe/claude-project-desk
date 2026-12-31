import { ImageView } from './ImageView';
import { copyFile, dropDoc, isRaster } from '../imageDoc';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import Editor, { DiffEditor, type OnMount } from '@monaco-editor/react';
import type { editor as MonacoEditor } from 'monaco-editor';
import {
  CheckCheck,
  FileCode2,
  FileDiff,
  FileText,
  Keyboard,
  RotateCcw,
  Save,
  Sparkles,
  X,
} from 'lucide-react';
import '../monaco';
import { apiMarkSent } from '../api';
import {
  selectActiveDiff,
  selectActiveProject,
  selectActiveTab,
  selectActiveTabs,
  selectActiveViewMode,
  useDesk,
} from '../store';
import { cx, errorMessage, languageForPath, languageLabel } from '../utils';
import { Spinner } from './Modal';

const EDITOR_OPTIONS: MonacoEditor.IStandaloneEditorConstructionOptions = {
  fontSize: 13,
  fontFamily: "'JetBrains Mono', 'Cascadia Code', 'Fira Code', Consolas, monospace",
  fontLigatures: true,
  minimap: { enabled: false },
  smoothScrolling: true,
  cursorBlinking: 'smooth',
  cursorSmoothCaretAnimation: 'on',
  automaticLayout: true,
  scrollBeyondLastLine: false,
  padding: { top: 10, bottom: 10 },
  renderLineHighlight: 'all',
  tabSize: 2,
  wordWrap: 'off',
  bracketPairColorization: { enabled: true },
  guides: { bracketPairs: 'active', indentation: true },
  scrollbar: { verticalScrollbarSize: 10, horizontalScrollbarSize: 10, useShadows: false },
  overviewRulerBorder: false,
  stickyScroll: { enabled: false },
  lineNumbersMinChars: 4,
  fixedOverflowWidgets: true,
};

const DIFF_OPTIONS: MonacoEditor.IDiffEditorConstructionOptions = {
  fontSize: 13,
  fontFamily: "'JetBrains Mono', 'Cascadia Code', 'Fira Code', Consolas, monospace",
  fontLigatures: true,
  minimap: { enabled: false },
  automaticLayout: true,
  scrollBeyondLastLine: false,
  renderSideBySide: true,
  readOnly: true,
  originalEditable: false,
  wordWrap: 'off',
  diffWordWrap: 'off',
  padding: { top: 10, bottom: 10 },
  scrollbar: { verticalScrollbarSize: 10, horizontalScrollbarSize: 10, useShadows: false },
  overviewRulerBorder: false,
  renderOverviewRuler: false,
};

function tabDisplayName(path: string): string {
  const parts = path.split('/');
  return parts[parts.length - 1] || path;
}

export function EditorArea() {
  const projectId = useDesk((s) => s.activeProjectId);
  const project = useDesk(selectActiveProject);
  const tabs = useDesk(selectActiveTabs);
  const activeTab = useDesk(selectActiveTab);
  const viewMode = useDesk(selectActiveViewMode);
  const diff = useDesk(selectActiveDiff);
  const reveal = useDesk((s) => s.reveal);
  const tree = useDesk((s) => (s.activeProjectId ? s.treeByProject[s.activeProjectId] ?? null : null));

  const setActiveFile = useDesk((s) => s.setActiveFile);
  const closeTab = useDesk((s) => s.closeTab);
  const updateTab = useDesk((s) => s.updateTab);
  const saveTab = useDesk((s) => s.saveTab);
  const reloadTab = useDesk((s) => s.reloadTab);
  const setViewMode = useDesk((s) => s.setViewMode);
  const closeGitDiff = useDesk((s) => s.closeGitDiff);
  const clearReveal = useDesk((s) => s.clearReveal);
  const openModal = useDesk((s) => s.openModal);
  const toast = useDesk((s) => s.toast);
  const log = useDesk((s) => s.log);

  const editorRef = useRef<MonacoEditor.IStandaloneCodeEditor | null>(null);
  const [mountedTick, setMountedTick] = useState(0);
  const [marking, setMarking] = useState(false);

  const dirty = !!activeTab && !activeTab.loading && !activeTab.error && activeTab.content !== activeTab.savedContent;

  const saveRef = useRef<() => void>(() => undefined);
  saveRef.current = () => {
    if (!activeTab || activeTab.loading || activeTab.error) return;
    if (!dirty) {
      toast('info', 'Không có thay đổi nào cần lưu.');
      return;
    }
    void saveTab(activeTab.path);
  };

  const copyFileRef = useRef<() => Promise<void>>(async () => undefined);
  copyFileRef.current = async () => {
    if (!projectId || !activeTab || activeTab.loading || activeTab.error) return;
    if (dirty) {
      // Lưu trước để không dán ra bản cũ; lưu lỗi thì thôi.
      await saveTab(activeTab.path);
      const tab = (useDesk.getState().tabsByProject[projectId] ?? []).find((t) => t.path === activeTab.path);
      if (tab && tab.content !== tab.savedContent) return;
    }
    await copyFile(projectId, activeTab.path);
  };
  const [svgPreview, setSvgPreview] = useState<string | null>(null);
  const isSvg = !!activeTab && /\.svg$/i.test(activeTab.path);
  const showImage = !!activeTab && (isRaster(activeTab.path) || (isSvg && svgPreview === activeTab.path));

  const handleMount: OnMount = useCallback((editor, monaco) => {
    editorRef.current = editor;
    editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => saveRef.current());
    // Ctrl+C khi không bôi đen = copy cả file. Chỉ chạy khi con trỏ đang ở trong khung soạn thảo.
    editor.onKeyDown((e) => {
      if (!e.ctrlKey || e.shiftKey || e.altKey || e.keyCode !== monaco.KeyCode.KeyC) return;
      if (!editor.getSelections()?.every((range) => range.isEmpty())) return;
      e.preventDefault();
      e.stopPropagation();
      void copyFileRef.current();
    });
    setMountedTick((tick) => tick + 1);
  }, []);

  // Di chuyển con trỏ tới kết quả tìm kiếm khi tab đã mở xong.
  useEffect(() => {
    if (!reveal || viewMode !== 'code') return;
    if (!projectId || reveal.projectId !== projectId) return;
    if (!activeTab || activeTab.path !== reveal.path || activeTab.loading || activeTab.error) return;
    const editor = editorRef.current;
    if (!editor) return;
    const line = Math.max(1, reveal.line);
    const column = Math.max(1, reveal.column);
    editor.revealLineInCenter(line);
    editor.setPosition({ lineNumber: line, column });
    editor.focus();
    clearReveal();
  }, [reveal, activeTab, viewMode, projectId, mountedTick, clearReveal]);

  // Khi đổi project, đóng tham chiếu editor cũ (component được giữ nguyên nhưng model đổi theo path).
  useEffect(() => {
    editorRef.current = null;
  }, [projectId]);

  const markSent = async () => {
    if (!projectId || !activeTab || activeTab.loading || activeTab.error || marking) return;
    setMarking(true);
    try {
      await apiMarkSent(projectId, [activeTab.path]);
      log('ok', `Đã đánh dấu ${activeTab.path} là bản vừa gửi/sao chép sang Claude.`);
      toast('success', 'Đã lưu mốc “đã gửi Claude” cho file này.');
    } catch (error) {
      toast('error', errorMessage(error));
    } finally {
      setMarking(false);
    }
  };

  const markAllSent = async () => {
    if (!projectId || marking) return;
    setMarking(true);
    try {
      await apiMarkSent(projectId, null);
      log('ok', 'Đã đánh dấu toàn bộ file hiện tại là đã gửi/sao chép sang Claude.');
      toast('success', 'Đã lưu mốc “đã gửi Claude” cho toàn bộ dự án.');
    } catch (error) {
      toast('error', errorMessage(error));
    } finally {
      setMarking(false);
    }
  };

  const fileCount = useMemo(() => {
    const count = (nodes: { is_dir: boolean; children: unknown[] }[]): number =>
      nodes.reduce<number>((sum, n) => sum + (n.is_dir ? count(n.children as { is_dir: boolean; children: unknown[] }[]) : 1), 0);
    return tree ? count(tree.nodes) : 0;
  }, [tree]);

  if (!projectId) return null;

  const showingDiff = viewMode === 'diff' && !!diff;

  return (
    <section className="editor-area">
      <div className="tabbar">
        <div className="tabs">
          {tabs.length === 0 && <span className="tabs-empty">Chưa có tab nào</span>}
          {tabs.map((tab) => {
            const active = activeTab?.path === tab.path && !showingDiff;
            const tabDirty = !tab.loading && !tab.error && tab.content !== tab.savedContent;
            return (
              <div
                key={tab.path}
                className={cx('tab', active && 'active', tabDirty && 'dirty')}
                title={tab.path}
                onAuxClick={(event) => {
                  if (event.button === 1) {
                    event.preventDefault();
                    closeTab(tab.path);
                  }
                }}
              >
                <button
                  type="button"
                  className="tab-main"
                  onClick={() => setActiveFile(tab.path)}
                >
                  <FileCode2 size={13} className="tab-ico" />
                  <span className="tab-name">{tabDisplayName(tab.path)}</span>
                  {tabDirty && <span className="tab-dot" />}
                </button>
                <button
                  type="button"
                  className="tab-close"
                  onClick={(event) => {
                    event.stopPropagation();
                    closeTab(tab.path);
                  }}
                  title="Đóng tab"
                >
                  <X size={12} />
                </button>
              </div>
            );
          })}
        </div>
        <div className="tab-actions">
          {showingDiff ? (
            <button type="button" className="btn small ghost" onClick={closeGitDiff} title="Đóng chế độ diff">
              <FileDiff size={13} /> Đóng diff
            </button>
          ) : (
            activeTab &&
            !activeTab.loading &&
            !activeTab.error && (
              <>
                <button
                  type="button"
                  className={cx('btn small', dirty && 'primary')}
                  onClick={() => void saveTab(activeTab.path)}
                  disabled={!dirty}
                  title="Lưu file (Ctrl+S)"
                >
                  <Save size={13} /> Lưu
                </button>
                <button
                  type="button"
                  className="btn small ghost"
                  onClick={() => void markSent()}
                  disabled={marking}
                  title="Đánh dấu file này là bản vừa sao chép/gửi sang Claude — dùng để cảnh báo khi file thay đổi trước lúc áp dụng"
                >
                  <CheckCheck size={13} /> Đã gửi Claude
                </button>
                {!dirty && (
                  <button
                    type="button"
                    className="icon-btn"
                    onClick={() => void reloadTab(activeTab.path)}
                    title="Tải lại file từ đĩa"
                  >
                    <RotateCcw size={13} />
                  </button>
                )}
              </>
            )
          )}
        </div>
      </div>

      {!showingDiff && activeTab?.stale && (
        <div className="conflict-banner">
          <span>
            <b>File đã thay đổi bên ngoài</b> kể từ lúc mở (hoặc ứng dụng vừa áp dụng thay đổi khác). Bản đang sửa chưa
            được ghi đè.
          </span>
          <div className="conflict-actions">
            <button
              type="button"
              className="btn small"
              onClick={() => void reloadTab(activeTab.path)}
              title="Bỏ bản đang sửa và đọc lại file từ đĩa"
            >
              Tải lại từ đĩa
            </button>
            <button
              type="button"
              className="btn small danger"
              onClick={() => void saveTab(activeTab.path, true)}
              title="Ghi đè file trên đĩa bằng bản đang sửa"
            >
              Ghi đè
            </button>
          </div>
        </div>
      )}

      {!showingDiff && isSvg && activeTab && (
        <button
          type="button"
          className="btn small ghost svg-toggle"
          onClick={async () => {
            if (svgPreview === activeTab.path) return setSvgPreview(null);
            if (dirty) await saveTab(activeTab.path);
            if (projectId) dropDoc(projectId, activeTab.path);
            setSvgPreview(activeTab.path);
          }}
        >
          {svgPreview === activeTab.path ? 'Xem code' : 'Xem ảnh'}
        </button>
      )}
      <div className="editor-body">
        {showingDiff && diff ? (
          <div className="diff-view">
            <div className="diff-header">
              <span className="diff-title">
                <FileDiff size={14} /> {diff.path}
                <span className="diff-vs">so với HEAD</span>
              </span>
              <span className="diff-meta">
                {diff.existed_in_head ? 'có trong HEAD' : 'file mới'} ·{' '}
                {diff.exists_in_worktree ? 'có trong working tree' : 'đã xóa khỏi working tree'} ·{' '}
                {languageLabel(diff.path)}
              </span>
            </div>
            {diff.note && <div className="diff-note">{diff.note}</div>}
            {diff.binary ? (
              <div className="editor-placeholder">
                <FileDiff size={30} />
                <h3>Không hiển thị diff văn bản</h3>
                <p>{diff.note ?? 'File nhị phân hoặc quá lớn.'}</p>
              </div>
            ) : (
              <div className="diff-editor-host">
                <div className="diff-side-labels">
                  <span>HEAD</span>
                  <span>Working tree</span>
                </div>
                <DiffEditor
                  original={diff.original}
                  modified={diff.modified}
                  language={languageForPath(diff.path)}
                  theme="desk-dark"
                  options={DIFF_OPTIONS}
                  loading={
                    <div className="editor-loading">
                      <Spinner /> Đang chuẩn bị diff…
                    </div>
                  }
                />
              </div>
            )}
          </div>
        ) : activeTab && projectId && showImage ? (
          <ImageView key={`${projectId}/${activeTab.path}`} pid={projectId} path={activeTab.path} />
        ) : !activeTab ? (
          <div className="editor-placeholder welcome-editor">
            <div className="placeholder-glow" />
            <FileCode2 size={34} />
            <h3>{project?.name ?? 'Dự án'}</h3>
            <p className="placeholder-path" title={project?.source_path}>
              {project?.source_path}
            </p>
            <p className="placeholder-lead">
              Chọn một file ở cây thư mục bên trái để bắt đầu chỉnh sửa. {fileCount > 0 ? `Dự án có ${fileCount} file.` : ''}
            </p>
            <div className="shortcut-grid">
              <div>
                <kbd>Ctrl</kbd>+<kbd>S</kbd>
                <span>Lưu file đang sửa</span>
              </div>
              <div>
                <kbd>Ctrl</kbd>+<kbd>B</kbd>
                <span>Ẩn / hiện studio</span>
              </div>
              <div>
                <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd>
                <span>Ẩn / hiện khung Claude</span>
              </div>
              <div>
                <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>
                <span>Mở bảng tìm kiếm trong dự án</span>
              </div>
              <div>
                <kbd>Ctrl</kbd>+<kbd>`</kbd>
                <span>Ẩn / hiện terminal &amp; nhật ký</span>
              </div>
            </div>
            <div className="placeholder-actions">
              <button type="button" className="btn small" onClick={() => void markAllSent()} disabled={marking}>
                <CheckCheck size={13} /> Đánh dấu toàn bộ đã gửi Claude
              </button>
              <button
                type="button"
                className="btn small ghost"
                onClick={() => openModal({ kind: 'projectProfiles' })}
                title="Quản lý hồ sơ Claude đang liên kết với dự án"
              >
                <Sparkles size={13} /> Hồ sơ Claude của dự án
              </button>
            </div>
            <p className="placeholder-note">
              <FileText size={12} /> Mẹo: tải file Claude tạo về (ZIP hoặc file rời) → ứng dụng mở màn hình xem lại
              từng thay đổi trước khi ghi vào source. Áp dụng xong vẫn có thể Hoàn tác.
            </p>
          </div>
        ) : activeTab.loading ? (
          <div className="editor-placeholder">
            <Spinner size={20} />
            <p>Đang đọc {activeTab.path}…</p>
          </div>
        ) : activeTab.error ? (
          <div className="editor-placeholder error">
            <FileCode2 size={30} />
            <h3>Không mở được file</h3>
            <p>{activeTab.error}</p>
            <div className="placeholder-actions">
              <button type="button" className="btn small" onClick={() => void reloadTab(activeTab.path)}>
                <RotateCcw size={13} /> Thử lại
              </button>
              <button type="button" className="btn small ghost" onClick={() => closeTab(activeTab.path)}>
                Đóng tab
              </button>
            </div>
          </div>
        ) : (
          <Editor
            path={`${projectId}/${activeTab.path}`}
            language={languageForPath(activeTab.path)}
            value={activeTab.content}
            theme="desk-dark"
            options={EDITOR_OPTIONS}
            onChange={(value) => updateTab(activeTab.path, value ?? '')}
            onMount={handleMount}
            loading={
              <div className="editor-loading">
                <Spinner /> Đang nạp trình soạn thảo…
              </div>
            }
          />
        )}
      </div>

      <div className="editor-statusline">
        {showingDiff && diff ? (
          <>
            <span>
              <FileDiff size={12} /> Chế độ xem diff (chỉ đọc)
            </span>
            <span className="grow" />
            <span>{languageLabel(diff.path)}</span>
          </>
        ) : activeTab ? (
          <>
            <span>
              <Keyboard size={12} /> {activeTab.path}
              {dirty ? ' · chưa lưu' : ' · đã lưu'}
            </span>
            <span className="grow" />
            <span>{languageLabel(activeTab.path)}</span>
            <span>{activeTab.content.split('\n').length} dòng</span>
          </>
        ) : (
          <>
            <span>Sẵn sàng</span>
            <span className="grow" />
            <span>Claude Project Desk</span>
          </>
        )}
      </div>
    </section>
  );
}
