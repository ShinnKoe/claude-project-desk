import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { DiffEditor } from '@monaco-editor/react';
import type { editor as MonacoEditor } from 'monaco-editor';
import {
  AlertTriangle,
  Check,
  CheckCheck,
  ChevronRight,
  CircleAlert,
  FileArchive,
  FileDiff,
  FilePlus2,
  FileText,
  FolderInput,
  Info,
  PencilLine,
  RotateCcw,
  ShieldAlert,
  Sparkles,
  Undo2,
  X,
} from 'lucide-react';
import '../monaco';
import * as api from '../api';
import { useDesk } from '../store';
import type {
  ApplyResult,
  ReviewDecision,
  ReviewItem,
  ReviewPlan,
  ReviewPreview,
  ReviewStatus,
} from '../types';
import { cx, errorMessage, formatBytes, formatDateTime, languageForPath, languageLabel, stripConflictPrefix } from '../utils';
import { undoBackup } from '../undo';
import { Modal, Notice, Spinner } from '../components/Modal';

const STATUS_META: Record<ReviewStatus, { label: string; hint: string }> = {
  added: { label: 'Mới', hint: 'File chưa có trong source — sẽ được thêm mới' },
  modified: { label: 'Đã sửa', hint: 'File đã có trong source và nội dung sẽ thay đổi' },
  unchanged: { label: 'Không đổi', hint: 'Nội dung giống hệt file đang có trong source' },
  needs_target: { label: 'Cần chọn đích', hint: 'Chưa xác định được file đích trong dự án' },
  blocked: { label: 'Bị chặn', hint: 'Không được phép ghi vào đích này' },
};

const PREVIEW_EDITOR_OPTIONS: MonacoEditor.IStandaloneEditorConstructionOptions = {
  fontSize: 12.5,
  fontFamily: "'JetBrains Mono', 'Cascadia Code', Consolas, monospace",
  readOnly: true,
  minimap: { enabled: false },
  automaticLayout: true,
  scrollBeyondLastLine: false,
  lineNumbersMinChars: 4,
  padding: { top: 8, bottom: 8 },
  scrollbar: { verticalScrollbarSize: 10, horizontalScrollbarSize: 10, useShadows: false },
  wordWrap: 'off',
  renderLineHighlight: 'none',
};

const DIFF_EDITOR_OPTIONS: MonacoEditor.IDiffEditorConstructionOptions = {
  ...PREVIEW_EDITOR_OPTIONS,
  renderSideBySide: true,
  originalEditable: false,
  readOnly: true,
  renderOverviewRuler: false,
  diffWordWrap: 'off',
  scrollbar: { verticalScrollbarSize: 10, horizontalScrollbarSize: 10, useShadows: false, alwaysConsumeMouseWheel: false },
};

function StatusPill({ status, small = false }: { status: ReviewStatus; small?: boolean }) {
  const meta = STATUS_META[status];
  return (
    <span className={cx('review-pill', `st-${status}`, small && 'small')} title={meta.hint}>
      {meta.label}
    </span>
  );
}

interface Decisions {
  [itemId: string]: { selected: boolean; target: string | null };
}

export function ReviewModal({
  projectId,
  downloadId,
  onClose,
}: {
  projectId: string;
  downloadId: string;
  onClose: () => void;
}) {
  const [plan, setPlan] = useState<ReviewPlan | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [decisions, setDecisions] = useState<Decisions>({});
  const [activeId, setActiveId] = useState<string | null>(null);
  const [previews, setPreviews] = useState<Record<string, ReviewPreview>>({});
  const [targetDraft, setTargetDraft] = useState('');
  const [applyBusy, setApplyBusy] = useState(false);
  const [applyError, setApplyError] = useState<string | null>(null);
  const [result, setResult] = useState<ApplyResult | null>(null);
  const [undoBusy, setUndoBusy] = useState(false);
  const [undone, setUndone] = useState(false);
  const [onlySelected, setOnlySelected] = useState(false);

  const inflightRef = useRef<Set<string>>(new Set());
  const autoSelectRef = useRef<string | null>(null);
  const activeKeyRef = useRef<string | null>(null);
  const loadSeqRef = useRef(0);

  /** null = để app tự quyết định theo cấu trúc source. */
  const [keepRoot, setKeepRoot] = useState<boolean | null>(null);
  const discard = () =>
    useDesk.getState().askConfirm({
      title: 'Bỏ file này?',
      message: 'Mục này bị xóa khỏi lịch sử áp dụng, không ghi gì vào source. File gốc bên ngoài vẫn giữ nguyên.',
      confirmLabel: 'Bỏ file',
      danger: true,
      onConfirm: async () => {
        try {
          await api.apiDiscardDownload(projectId, downloadId);
          await useDesk.getState().refreshBootstrap();
          onClose();
        } catch (error) {
          useDesk.getState().toast('error', errorMessage(error));
        }
      },
    });

  const loadPlan = useCallback(async () => {
    const seq = ++loadSeqRef.current;
    setLoading(true);
    setLoadError(null);
    setApplyError(null);
    setResult(null);
    setUndone(false);
    inflightRef.current.clear();
    autoSelectRef.current = null;
    try {
      const p = await api.apiInspectDownload(projectId, downloadId, keepRoot);
      if (seq !== loadSeqRef.current) return;
      const dec: Decisions = {};
      for (const item of p.items) {
        dec[item.id] = { selected: item.selected, target: item.target };
      }
      setPlan(p);
      setDecisions(dec);
      setPreviews({});
      setActiveId(p.items.find((i) => i.selected)?.id ?? p.items[0]?.id ?? null);
      setOnlySelected(false);
    } catch (error) {
      if (seq !== loadSeqRef.current) return;
      setPlan(null);
      setLoadError(errorMessage(error));
    } finally {
      if (seq === loadSeqRef.current) setLoading(false);
    }
  }, [projectId, downloadId, keepRoot]);

  useEffect(() => {
    void loadPlan();
  }, [loadPlan]);

  const archive = !!plan?.archive;
  const activeItem = plan?.items.find((i) => i.id === activeId) ?? null;

  const targetOf = useCallback(
    (item: ReviewItem): string | null => {
      if (archive) return item.target;
      const raw = decisions[item.id]?.target ?? item.target ?? '';
      const trimmed = raw.trim();
      return trimmed ? trimmed : null;
    },
    [archive, decisions],
  );

  const keyFor = useCallback((itemId: string, target: string | null) => `${downloadId}|${itemId}|${target ?? ''}`, [downloadId]);

  const statusOf = useCallback(
    (item: ReviewItem): ReviewStatus => {
      const preview = previews[keyFor(item.id, targetOf(item))];
      return preview?.resolved_status ?? item.status;
    },
    [previews, keyFor, targetOf],
  );

  const activeTarget = activeItem ? targetOf(activeItem) : null;
  const previewKey = activeItem ? keyFor(activeItem.id, activeTarget) : null;
  activeKeyRef.current = previewKey;

  const activeItemId = activeItem?.id ?? null;
  const activeDecidedTarget = activeItem ? decisions[activeItem.id]?.target ?? null : null;

  // Đồng bộ ô nhập đích với mục đang chọn.
  useEffect(() => {
    if (!activeItemId) {
      setTargetDraft('');
      return;
    }
    const item = plan?.items.find((i) => i.id === activeItemId);
    setTargetDraft(activeDecidedTarget ?? item?.target ?? '');
  }, [activeItemId, activeDecidedTarget, plan]);

  // Tải trước nội dung xem trước cho mục đang chọn (cache theo mục + đích).
  useEffect(() => {
    if (!plan || !activeItem || !previewKey) return;
    if (previews[previewKey] || inflightRef.current.has(previewKey)) return;
    const key = previewKey;
    const itemId = activeItem.id;
    const target = activeTarget;
    const seq = loadSeqRef.current;
    inflightRef.current.add(key);
    api
      .apiPreviewReviewItem(projectId, downloadId, itemId, target)
      .then((preview) => {
        if (seq !== loadSeqRef.current) return;
        setPreviews((prev) => ({ ...prev, [key]: preview }));
        if (!archive && activeKeyRef.current === key && autoSelectRef.current === itemId) {
          autoSelectRef.current = null;
          const applicable = preview.resolved_status === 'added' || preview.resolved_status === 'modified';
          setDecisions((prev) => {
            const cur = prev[itemId];
            if (!cur) return prev;
            return { ...prev, [itemId]: { ...cur, selected: applicable } };
          });
        }
      })
      .catch((error) => {
        if (seq !== loadSeqRef.current) return;
        const failed: ReviewPreview = {
          item_id: itemId,
          target,
          resolved_status: null,
          changed_since_sent: false,
          original: null,
          modified: null,
          binary: false,
          message: null,
          error: errorMessage(error),
        };
        setPreviews((prev) => ({ ...prev, [key]: failed }));
      })
      .finally(() => {
        inflightRef.current.delete(key);
      });
  }, [plan, activeItem, activeTarget, previewKey, previews, projectId, downloadId, archive]);

  const stats = useMemo(() => {
    const out = { added: 0, modified: 0, unchanged: 0, needs_target: 0, blocked: 0, selected: 0, selectedApplicable: 0 };
    if (!plan) return out;
    for (const item of plan.items) {
      const st = statusOf(item);
      out[st] += 1;
      const sel = !!decisions[item.id]?.selected;
      if (sel) {
        out.selected += 1;
        if (st === 'added' || st === 'modified' || st === 'unchanged') out.selectedApplicable += 1;
      }
    }
    return out;
  }, [plan, decisions, statusOf]);

  const toggleItem = (item: ReviewItem) => {
    const st = statusOf(item);
    if (st === 'blocked' || st === 'needs_target') return;
    setDecisions((prev) => {
      const cur = prev[item.id] ?? { selected: false, target: item.target };
      return { ...prev, [item.id]: { ...cur, selected: !cur.selected } };
    });
  };

  const selectAllApplicable = () => {
    if (!plan) return;
    setDecisions((prev) => {
      const next: Decisions = { ...prev };
      for (const item of plan.items) {
        const st = statusOf(item);
        if (st === 'added' || st === 'modified' || st === 'unchanged') {
          next[item.id] = { selected: true, target: targetOf(item) ?? next[item.id]?.target ?? null };
        }
      }
      return next;
    });
  };

  const deselectAll = () => {
    setDecisions((prev) => {
      const next: Decisions = {};
      for (const [id, value] of Object.entries(prev)) next[id] = { ...value, selected: false };
      return next;
    });
  };

  const applyTarget = (rawValue: string) => {
    if (!plan || !activeItem) return;
    const value = rawValue.trim();
    const current = decisions[activeItem.id]?.target ?? null;
    if ((value || null) === current) return;
    const key = keyFor(activeItem.id, value || null);
    const cached = previews[key];
    let selected = decisions[activeItem.id]?.selected ?? false;
    if (cached) {
      selected = cached.resolved_status === 'added' || cached.resolved_status === 'modified';
    } else {
      autoSelectRef.current = activeItem.id;
    }
    setDecisions((prev) => ({
      ...prev,
      [activeItem.id]: { selected, target: value || null },
    }));
  };

  const handleApply = async () => {
    if (!plan || applyBusy) return;
    setApplyError(null);
    const chosen = plan.items.filter((item) => {
      const st = statusOf(item);
      return !!decisions[item.id]?.selected && (st === 'added' || st === 'modified' || st === 'unchanged');
    });
    if (chosen.length === 0) {
      setApplyError('Chưa chọn file nào để áp dụng. Hãy tick ít nhất một file “Mới” hoặc “Đã sửa”.');
      return;
    }
    const missingTargets = chosen.filter((item) => !archive && !targetOf(item));
    if (missingTargets.length > 0) {
      setApplyError(`Cần chọn đường dẫn đích cho: ${missingTargets.map((i) => i.source_name).join(', ')}.`);
      return;
    }
    const payload: ReviewDecision[] = chosen.map((item) => ({
      item_id: item.id,
      selected: true,
      target: archive ? item.target : targetOf(item),
    }));
    setApplyBusy(true);
    try {
      const res = await api.apiApplyReview(projectId, downloadId, payload);
      setResult(res);
      setUndone(false);
      const store = useDesk.getState();
      store.log(
        'ok',
        `Đã áp dụng ${res.applied.length} file từ “${plan.archive_name}” vào dự án “${plan.project_name}”. Bản sao lưu: ${res.backup_id}.`,
      );
      store.toast('success', `Đã áp dụng ${res.applied.length} file vào source. Có thể hoàn tác nếu cần.`);
      await store.refreshDownloads();
      await store.refreshTree(projectId);
      await store.refreshGit(projectId);
      if (useDesk.getState().activeProjectId === projectId) useDesk.getState().refreshActiveFile();
    } catch (error) {
      const message = errorMessage(error);
      setApplyError(message);
      useDesk.getState().toast('error', message);
      useDesk.getState().log('error', `Áp dụng file thất bại: ${message}`);
    } finally {
      setApplyBusy(false);
    }
  };

  const handleUndo = async () => {
    if (!result || undoBusy) return;
    setUndoBusy(true);
    try {
      const ok = await undoBackup(projectId, result.backup_id);
      if (ok) setUndone(true);
    } finally {
      setUndoBusy(false);
    }
  };

  const shownItems = useMemo(() => {
    if (!plan) return [];
    if (!onlySelected) return plan.items;
    return plan.items.filter((item) => {
      const st = statusOf(item);
      return st === 'added' || st === 'modified';
    });
  }, [plan, onlySelected, statusOf]);

  const preview = previewKey ? previews[previewKey] : undefined;
  const previewStatus = activeItem ? statusOf(activeItem) : null;
  const activeDecision = activeItem ? decisions[activeItem.id] : undefined;
  const activeSelectable = previewStatus === 'added' || previewStatus === 'modified' || previewStatus === 'unchanged';

  // ------------------------------------------------------------------ render

  let body: ReactNode;

  if (loading) {
    body = (
      <div className="review-state">
        <Spinner size={22} />
        <h3>Đang phân tích file…</h3>
        <p>Đọc nội dung, so khớp với source hiện tại và chuẩn bị bản xem trước.</p>
      </div>
    );
  } else if (loadError || !plan) {
    body = (
      <div className="review-state error">
        <CircleAlert size={30} />
        <h3>Không thể xem lại file này</h3>
        <p>{loadError ?? 'Lỗi không xác định.'}</p>
        <div className="placeholder-actions">
          <button type="button" className="btn" onClick={() => void loadPlan()}>
            <RotateCcw size={14} /> Thử lại
          </button>
          <button type="button" className="btn ghost" onClick={onClose}>
            Đóng
          </button>
        </div>
      </div>
    );
  } else if (result) {
    const warnings = result.applied.filter((f) => f.changed_since_sent);
    body = (
      <div className="review-result">
        <div className="review-result-hero">
          <div className="result-badge">
            <CheckCheck size={26} />
          </div>
          <h3>{undone ? 'Đã hoàn tác lần áp dụng' : `Đã áp dụng ${result.applied.length} file vào source`}</h3>
          <p>
            Dự án <b>{plan.project_name}</b> · lúc {formatDateTime(result.applied_at)}
          </p>
        </div>

        {undone ? (
          <Notice kind="info">
            <Undo2 size={14} /> Các file đã được khôi phục về trạng thái trước khi áp dụng. Bạn có thể đóng hộp thoại này.
          </Notice>
        ) : (
          <Notice kind={warnings.length > 0 ? 'warn' : 'success'}>
            {warnings.length > 0 ? <AlertTriangle size={14} /> : <Check size={14} />}
            {warnings.length > 0
              ? `${warnings.length} file đã thay đổi trong source kể từ lần sao chép/gửi Claude gần nhất (đã được ghi đè theo yêu cầu).`
              : 'Nội dung đã được ghi vào source. Bản sao lưu các file cũ được tạo trước khi ghi để có thể hoàn tác.'}
          </Notice>
        )}

        <div className="result-list">
          {result.applied.map((file) => (
            <div key={file.path} className="result-row">
              <span className={cx('review-pill', `st-${file.action === 'added' ? 'added' : 'modified'}`, 'small')}>
                {file.action === 'added' ? 'Mới' : file.action === 'modified' ? 'Đã sửa' : 'Không đổi'}
              </span>
              <code className="result-path" title={file.path}>
                {file.path}
              </code>
              {file.changed_since_sent && (
                <span className="result-warn" title="File trong source đã thay đổi kể từ lần bạn sao chép/gửi Claude gần nhất">
                  <AlertTriangle size={12} /> đã đổi từ lần gửi Claude
                </span>
              )}
              <span className="result-backup">{file.backup_existed ? 'có bản sao lưu' : 'file mới thêm'}</span>
            </div>
          ))}
        </div>

        <div className="result-backup-line">
          Mã bản sao lưu: <code>{result.backup_id}</code>
          {result.skipped > 0 && <span> · {result.skipped} mục không được chọn</span>}
        </div>

        {applyError && <Notice kind="error">{applyError}</Notice>}
      </div>
    );
  } else {
    const hasBaseline = !!plan.baseline_updated_at;
    body = (
      <div className="review-layout">
        <aside className="review-side">
          <div className="review-summary">
            <div className="review-summary-top">
              {plan.archive ? <FileArchive size={18} /> : <FileText size={18} />}
              <div>
                <strong title={plan.archive_name}>{plan.archive_name}</strong>
                <small>
                  {plan.archive
                    ? `Gói ZIP · ${plan.items.length} file · ${formatBytes(plan.items.reduce((sum, i) => sum + i.size, 0))}`
                    : `File rời · ${formatBytes(plan.items[0]?.size ?? 0)}`}
                </small>
              </div>
            </div>
            <div className="review-stats">
              {stats.added > 0 && <span className="stat added">+{stats.added} mới</span>}
              {stats.modified > 0 && <span className="stat modified">~{stats.modified} sửa</span>}
              {stats.unchanged > 0 && <span className="stat unchanged">{stats.unchanged} không đổi</span>}
              {stats.needs_target > 0 && <span className="stat needs">{stats.needs_target} cần chọn đích</span>}
              {stats.blocked > 0 && <span className="stat blocked">{stats.blocked} bị chặn</span>}
            </div>
            {plan.root_folder && (
              <label className="review-note">
                <input
                  type="checkbox"
                  checked={!!plan.keep_root}
                  disabled={applyBusy}
                  onChange={(e) => setKeepRoot(e.target.checked)}
                />
                <FolderInput size={12} /> Giữ nguyên cấu trúc thư mục (<code>{plan.root_folder}/</code>)
              </label>
            )}
            {plan.skipped_entries.length > 0 && (
              <div className="review-note">
                <Info size={12} /> Bỏ qua {plan.skipped_entries.length} mục hệ thống (.git, .DS_Store, __MACOSX, .claude-project.json…).
              </div>
            )}
            {!hasBaseline && (
              <div className="review-note muted">
                <Info size={12} /> Chưa có mốc “đã gửi Claude” cho dự án này. Dùng nút “Đã gửi Claude” trong editor để bật cảnh báo
                khi file thay đổi giữa lúc gửi và lúc áp dụng.
              </div>
            )}
          </div>

          <div className="review-list-tools">
            <label className="check-line tight">
              <input type="checkbox" checked={onlySelected} onChange={(e) => setOnlySelected(e.target.checked)} />
              <span>Chỉ hiện file thay đổi</span>
            </label>
            <span className="grow" />
            <button type="button" className="link-btn" onClick={selectAllApplicable} disabled={stats.added + stats.modified + stats.unchanged === 0}>
              Chọn tất cả
            </button>
            <span className="dot-sep">·</span>
            <button type="button" className="link-btn" onClick={deselectAll} disabled={stats.selected === 0}>
              Bỏ chọn
            </button>
          </div>

          <div className="review-list">
            {shownItems.length === 0 && (
              <div className="review-list-empty">
                {onlySelected ? 'Không có file nào thay đổi. Bỏ tick “Chỉ hiện file thay đổi” để xem toàn bộ.' : 'Không có mục nào.'}
              </div>
            )}
            {shownItems.map((item) => {
              const st = statusOf(item);
              const dec = decisions[item.id];
              const selected = !!dec?.selected && (st === 'added' || st === 'modified' || st === 'unchanged');
              const disabled = st === 'blocked' || st === 'needs_target';
              const active = item.id === activeId;
              const target = targetOf(item);
              return (
                <div
                  key={item.id}
                  className={cx('review-item', active && 'active', selected && 'selected', `st-${st}`)}
                  onClick={() => setActiveId(item.id)}
                  role="button"
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      setActiveId(item.id);
                    }
                  }}
                >
                  <input
                    type="checkbox"
                    className="review-check"
                    checked={selected}
                    disabled={disabled}
                    onClick={(e) => e.stopPropagation()}
                    onChange={() => toggleItem(item)}
                    title={
                      disabled
                        ? st === 'blocked'
                          ? 'Không thể ghi vào đích này'
                          : 'Chọn đường dẫn đích trước khi áp dụng'
                        : selected
                          ? 'Bỏ chọn file này'
                          : 'Chọn file này để áp dụng'
                    }
                  />
                  <div className="review-item-main">
                    <div className="review-item-name" title={item.source_name}>
                      {item.source_name}
                    </div>
                    <div className="review-item-sub">
                      {target ? (
                        <span className="review-target" title={`Đích: ${target}`}>
                          → {target}
                        </span>
                      ) : (
                        <span className="review-target missing">chưa có đích</span>
                      )}
                    </div>
                    {item.note && st !== 'unchanged' && (
                      <div className={cx('review-item-note', (st === 'needs_target' || st === 'blocked') && 'warn')}>{item.note}</div>
                    )}
                  </div>
                  <div className="review-item-right">
                    <StatusPill status={st} small />
                    {item.changed_since_sent && st !== 'unchanged' && (
                      <span className="review-changed-flag" title="File trong source đã thay đổi kể từ lần sao chép/gửi Claude gần nhất">
                        <AlertTriangle size={11} /> đã đổi từ lần gửi
                      </span>
                    )}
                    <small className="review-size">{formatBytes(item.size)}</small>
                  </div>
                </div>
              );
            })}
          </div>
        </aside>

        <section className="review-preview">
          {!activeItem ? (
            <div className="review-preview-empty">
              <FileDiff size={26} />
              <p>Chọn một file bên trái để xem trước thay đổi.</p>
            </div>
          ) : (
            <>
              <header className="review-preview-head">
                <div className="review-preview-title">
                  <div className="review-preview-path">
                    {archive ? (
                      <>
                        <span className="review-source-name" title={activeItem.source_name}>
                          {activeItem.source_name}
                        </span>
                        <ChevronRight size={13} />
                        <code title={activeTarget ?? ''}>{activeTarget ?? '—'}</code>
                      </>
                    ) : (
                      <>
                        <span className="review-source-name" title={activeItem.source_name}>
                          {activeItem.source_name}
                        </span>
                        <ChevronRight size={13} />
                        <code>{activeTarget ?? 'chưa chọn đích'}</code>
                      </>
                    )}
                  </div>
                  <div className="review-preview-badges">
                    {previewStatus && <StatusPill status={previewStatus} small />}
                    {preview?.changed_since_sent && (
                      <span className="review-pill warn small">
                        <AlertTriangle size={11} /> Đã đổi từ lần gửi Claude
                      </span>
                    )}
                    <span className="badge">{languageLabel(activeTarget ?? activeItem.source_name)}</span>
                    {!archive && activeDecision?.target && activeKeyRef.current && !preview && (
                      <span className="review-pill small muted">
                        <Spinner size={10} /> Đang kiểm tra…
                      </span>
                    )}
                  </div>
                </div>

                {!archive && (
                  <div className="target-editor">
                    <label className="target-label" htmlFor="review-target-input">
                      <PencilLine size={12} /> Đường dẫn đích trong dự án (tương đối)
                    </label>
                    <div className="target-row">
                      <input
                        id="review-target-input"
                        value={targetDraft}
                        onChange={(e) => setTargetDraft(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            applyTarget(targetDraft);
                          }
                          if (e.key === 'Escape') {
                            setTargetDraft(activeDecision?.target ?? activeItem.target ?? '');
                            e.stopPropagation();
                          }
                        }}
                        onBlur={() => applyTarget(targetDraft)}
                        placeholder="vd: src/components/Button.tsx"
                        spellCheck={false}
                        autoComplete="off"
                      />
                      <button
                        type="button"
                        className="btn small primary"
                        disabled={(targetDraft.trim() || null) === (activeDecision?.target ?? null)}
                        onClick={() => applyTarget(targetDraft)}
                        title="Xác nhận đường dẫn đích và xem trước thay đổi"
                      >
                        <Check size={13} /> Áp dụng đích
                      </button>
                    </div>
                    {activeItem.candidates.length > 0 && (
                      <div className="candidate-list">
                        <span className="candidate-label">
                          {activeItem.candidates.length === 1
                            ? 'File cùng tên trong dự án:'
                            : `${activeItem.candidates.length} file cùng tên trong dự án — chọn một:`}
                        </span>
                        {activeItem.candidates.map((candidate) => {
                          const isCurrent = (activeDecision?.target ?? activeItem.target ?? null) === candidate;
                          return (
                            <button
                              key={candidate}
                              type="button"
                              className={cx('candidate-chip', isCurrent && 'active')}
                              onClick={() => {
                                setTargetDraft(candidate);
                                applyTarget(candidate);
                              }}
                              title={`Ghi vào ${candidate}`}
                            >
                              {isCurrent ? <Check size={11} /> : <FileText size={11} />} {candidate}
                            </button>
                          );
                        })}
                      </div>
                    )}
                    {activeItem.candidates.length === 0 && (
                      <div className="target-hint">
                        <Info size={12} /> Không tìm thấy file nào cùng tên trong dự án. Nhập đường dẫn tương đối (vd{' '}
                        <code>src/moi/file.ts</code>) để tạo file mới tại đúng vị trí, hoặc bỏ chọn file này.
                      </div>
                    )}
                  </div>
                )}
              </header>

              <div className="review-preview-body">
                {preview?.error ? (
                  <div className="review-preview-msg error">
                    <ShieldAlert size={24} />
                    <h4>Không xem trước được</h4>
                    <p>{stripConflictPrefix(preview.error)}</p>
                  </div>
                ) : !preview ? (
                  <div className="review-preview-msg">
                    <Spinner size={18} />
                    <p>Đang chuẩn bị bản xem trước…</p>
                  </div>
                ) : preview.binary || preview.modified === null || preview.original === null ? (
                  <div className="review-preview-msg">
                    <FileDiff size={26} />
                    <h4>Không có bản xem trước văn bản</h4>
                    <p>{preview.message ?? 'File nhị phân hoặc quá lớn để hiển thị. Bạn vẫn có thể áp dụng bình thường.'}</p>
                  </div>
                ) : previewStatus === 'needs_target' ? (
                  <div className="review-preview-msg">
                    <FilePlus2 size={26} />
                    <h4>Chọn đường dẫn đích</h4>
                    <p>Ứng dụng chưa xác định được file đích trong dự án. Hãy nhập đường dẫn hoặc chọn một gợi ý ở trên.</p>
                  </div>
                ) : (
                  <div className="review-diff">
                    <div className="diff-side-labels">
                      <span>{previewStatus === 'added' ? 'File mới (chưa có trong source)' : 'File hiện tại trong source'}</span>
                      <span>Nội dung từ {archive ? 'ZIP' : 'file'} của Claude</span>
                    </div>
                    <div className="review-diff-host">
                      <DiffEditor
                        original={preview.original}
                        modified={preview.modified}
                        language={languageForPath(preview.target ?? activeItem.source_name)}
                        theme="desk-dark"
                        options={DIFF_EDITOR_OPTIONS}
                        loading={
                          <div className="editor-loading">
                            <Spinner /> Đang nạp diff…
                          </div>
                        }
                      />
                    </div>
                  </div>
                )}
              </div>
            </>
          )}
        </section>
      </div>
    );
  }

  return (
    <Modal
      title="Xem lại file từ Claude"
      subtitle={
        plan
          ? `Dự án “${plan.project_name}” · chưa ghi gì vào source cho tới khi bạn bấm Áp dụng.`
          : 'Đối chiếu file Claude tạo với source hiện tại trước khi ghi.'
      }
      icon={<FileDiff size={18} />}
      onClose={() => {
        if (!applyBusy) onClose();
      }}
      width={1220}
      className="review-modal"
      footer={
        result ? (
          <>
            <span className="footer-note">
              {undone ? 'Đã hoàn tác xong.' : 'Bản sao lưu được giữ lại trong thư mục dữ liệu ứng dụng.'}
            </span>
            <button type="button" className="btn" disabled={undoBusy} onClick={() => void loadPlan()} title="Phân tích lại file và source hiện tại">
              <RotateCcw size={14} /> Xem lại từ đầu
            </button>
            {!undone && (
              <button type="button" className="btn" disabled={undoBusy} onClick={() => void handleUndo()}>
                {undoBusy ? <Spinner size={13} /> : <Undo2 size={14} />} Hoàn tác áp dụng
              </button>
            )}
            <button type="button" className="btn primary" onClick={onClose}>
              Đóng
            </button>
          </>
        ) : plan && !loading && !loadError ? (
          <>
            <span className="footer-note">
              <Sparkles size={12} /> Đã chọn <b>{stats.selectedApplicable}</b> / {plan.items.length} file để ghi
              {stats.selected > stats.selectedApplicable ? ` (${stats.selected - stats.selectedApplicable} mục chưa đủ điều kiện)` : ''}.
              {' '}File không được chọn sẽ giữ nguyên trong source.
            </span>
            <button type="button" className="btn ghost" onClick={discard} disabled={applyBusy}>
              Bỏ file này
            </button>
            <button type="button" className="btn" onClick={onClose} disabled={applyBusy}>
              Hủy
            </button>
            <button
              type="button"
              className="btn primary"
              disabled={applyBusy || stats.selectedApplicable === 0}
              onClick={() => void handleApply()}
              title="Ghi các file đã chọn vào source (có tạo bản sao lưu để hoàn tác)"
            >
              {applyBusy ? <Spinner size={13} /> : <CheckCheck size={14} />} Áp dụng {stats.selectedApplicable} file
            </button>
          </>
        ) : (
          <button type="button" className="btn primary" onClick={onClose}>
            Đóng
          </button>
        )
      }
    >
      {applyError && !result && (
        <div className="review-error-bar">
          <Notice kind="error">
            <CircleAlert size={14} /> {applyError}
            <button type="button" className="notice-x" onClick={() => setApplyError(null)} title="Ẩn thông báo">
              <X size={12} />
            </button>
          </Notice>
        </div>
      )}
      {body}
    </Modal>
  );
}
