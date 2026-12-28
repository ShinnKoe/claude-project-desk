import { invoke } from '@tauri-apps/api/core';
import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowDownToLine,
  ArrowUpFromLine,
  Check,
  ChevronDown,
  FileDiff,
  FileText,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequestArrow,
  Github,
  Link2,
  Plus,
  RefreshCw,
} from 'lucide-react';
import {
  apiGitBranches,
  apiGitCheckoutBranch,
  apiGitCommit,
  apiGitCreateBranch,
  apiGitInit,
  apiGitPull,
} from '../api';
import {
  MSG_NO_GITHUB_TOKEN,
  publishStatusLabel,
  selectActiveGit,
  useDesk,
} from '../store';
import type { GitActionResult, GitBranch as BranchInfo, GitCommitResult, GitFileChange } from '../types';
import { cx, errorMessage } from '../utils';
import { Spinner } from './Modal';

function badgeFor(file: GitFileChange): { letter: string; cls: string; title: string } {
  if (file.conflicted) return { letter: '!', cls: 'conflict', title: 'Xung đột' };
  if (file.untracked) return { letter: 'U', cls: 'untracked', title: 'File mới chưa được theo dõi' };
  const x = file.index_status !== ' ' && file.index_status !== '?' ? file.index_status : '';
  const y = file.worktree_status !== ' ' && file.worktree_status !== '?' ? file.worktree_status : '';
  const code = x || y || '?';
  switch (code) {
    case 'M':
      return { letter: 'M', cls: 'modified', title: x ? 'Đã sửa (đã stage)' : 'Đã sửa (chưa stage)' };
    case 'A':
      return { letter: 'A', cls: 'added', title: 'File mới đã stage' };
    case 'D':
      return { letter: 'D', cls: 'deleted', title: 'Đã xóa' };
    case 'R':
      return { letter: 'R', cls: 'renamed', title: 'Đổi tên' };
    case 'C':
      return { letter: 'C', cls: 'renamed', title: 'Sao chép' };
    case 'T':
      return { letter: 'T', cls: 'modified', title: 'Đổi kiểu file' };
    default:
      return { letter: code, cls: 'modified', title: `Trạng thái ${file.index_status}${file.worktree_status}` };
  }
}

export function GitPanel() {
  const projectId = useDesk((s) => s.activeProjectId);
  const status = useDesk(selectActiveGit);
  const publishing = useDesk((s) => s.publishing);
  const hasToken = useDesk((s) => !!s.github.active_account_id);
  const refreshGit = useDesk((s) => s.refreshGit);
  const refreshTree = useDesk((s) => s.refreshTree);
  const refreshActiveFile = useDesk((s) => s.refreshActiveFile);
  const openGitDiff = useDesk((s) => s.openGitDiff);
  const openFile = useDesk((s) => s.openFile);
  const openModal = useDesk((s) => s.openModal);
  const pushActive = useDesk((s) => s.pushActive);
  const retryPush = useDesk((s) => s.retryPush);
  const log = useDesk((s) => s.log);
  const toast = useDesk((s) => s.toast);

  const [busy, setBusy] = useState<string | null>(null);
  const [output, setOutput] = useState<{ text: string; ok: boolean } | null>(null);
  const [commitMessage, setCommitMessage] = useState('');
  const [stageAll, setStageAll] = useState(true);
  const [newBranch, setNewBranch] = useState('');
  const [branches, setBranches] = useState<BranchInfo[]>([]);

  const isRepo = !!status?.is_repo;
  const currentBranch = status?.branch ?? '';
  const statusKey = `${projectId}|${isRepo}|${currentBranch}|${status?.head_exists}|${status?.ahead}|${status?.behind}`;

  const loadBranches = useCallback(async () => {
    if (!projectId || !isRepo) {
      setBranches([]);
      return;
    }
    try {
      setBranches(await apiGitBranches(projectId));
    } catch {
      setBranches([]);
    }
  }, [projectId, isRepo]);

  useEffect(() => {
    void loadBranches();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [statusKey]);

  useEffect(() => {
    setOutput(null);
    setCommitMessage('');
    setNewBranch('');
  }, [projectId]);

  const publishLabel = publishStatusLabel(publishing, projectId);

  const run = async <T extends GitActionResult | GitCommitResult>(
    label: string,
    action: () => Promise<T>,
    options?: { reloadFiles?: boolean; onSuccess?: (result: T) => void },
  ): Promise<boolean> => {
    if (busy) return false;
    setBusy(label);
    try {
      const result = await action();
      const text = (result.output ?? '').trim();
      if (text) setOutput({ text, ok: true });
      options?.onSuccess?.(result);
      await refreshGit(projectId ?? undefined);
      if (options?.reloadFiles) {
        if (projectId) await refreshTree(projectId);
        refreshActiveFile();
      }
      return true;
    } catch (error) {
      const message = errorMessage(error);
      setOutput({ text: `${label}: ${message}`, ok: false });
      toast('error', message);
      log('error', `${label}: ${message}`);
      await refreshGit(projectId ?? undefined);
      return false;
    } finally {
      setBusy(null);
    }
  };

  const handleInit = () =>
    void run('Khởi tạo Git', async () => {
      if (!projectId) throw new Error('Chưa chọn dự án.');
      const result = await apiGitInit(projectId);
      log('ok', 'Đã khởi tạo repository Git (nhánh main).');
      toast('success', 'Đã khởi tạo Git cho dự án.');
      return result;
    });

  const handlePull = () =>
    void run('Pull', async () => {
      if (!projectId) throw new Error('Chưa chọn dự án.');
      const result = await apiGitPull(projectId);
      log('ok', 'Pull thành công.');
      toast('success', 'Đã pull thay đổi mới nhất.');
      return result;
    }, { reloadFiles: true });

  const handleCommit = async () => {
    if (!projectId) return;
    const message = commitMessage.trim();
    if (!message) {
      toast('warn', 'Nhập nội dung commit trước.');
      return;
    }
    const ok = await run('Commit', () => apiGitCommit(projectId, message, stageAll), {
      reloadFiles: true,
      onSuccess: (result) => {
        if ('commit' in result) {
          log('ok', `Đã commit ${result.commit}: ${message}`);
          toast('success', `Đã commit ${result.commit}.`);
        }
        setCommitMessage('');
      },
    });
    if (ok) void refreshGit(projectId);
  };

  const handleCreateBranch = async () => {
    if (!projectId) return;
    const name = newBranch.trim();
    if (!name) {
      toast('warn', 'Nhập tên nhánh mới.');
      return;
    }
    const ok = await run(`Tạo nhánh ${name}`, () => apiGitCreateBranch(projectId, name), {
      onSuccess: () => {
        log('ok', `Đã tạo và chuyển sang nhánh ${name}.`);
        toast('success', `Đã tạo nhánh ${name}.`);
        setNewBranch('');
      },
    });
    if (ok) void loadBranches();
  };

  const handleCheckout = async (name: string) => {
    if (!projectId || !name || name === currentBranch) return;
    const ok = await run(`Chuyển nhánh ${name}`, () => apiGitCheckoutBranch(projectId, name), {
      reloadFiles: true,
      onSuccess: () => {
        log('ok', `Đã chuyển sang nhánh ${name}.`);
        toast('success', `Đang ở nhánh ${name}.`);
      },
    });
    if (ok) void loadBranches();
  };

  const counts = useMemo(() => {
    const files = status?.files ?? [];
    return {
      total: files.length,
      staged: files.filter((f) => f.staged).length,
      unstaged: files.filter((f) => f.unstaged || f.untracked).length,
      conflicts: files.filter((f) => f.conflicted).length,
    };
  }, [status]);

  if (!projectId) return null;

  if (!status) {
    return (
      <div className="side-loading">
        <Spinner /> Đang đọc trạng thái Git…
      </div>
    );
  }

  return (
    <div className="git-panel">
      <div className="git-toolbar">
        <span className="git-toolbar-title">
          <GitBranch size={14} />
          {isRepo ? currentBranch || (status.detached ? 'HEAD tách rời' : 'Chưa có nhánh') : 'Chưa có Git'}
        </span>
        <button
          type="button"
          className="icon-btn"
          title="Làm mới trạng thái Git"
          onClick={() => {
            void refreshGit(projectId);
            void loadBranches();
          }}
        >
          <RefreshCw size={14} className={busy ? 'spin' : undefined} />
        </button>
      </div>

      {publishLabel && (
        <div className={cx('publish-banner', publishing.phase)}>
          {publishing.phase === 'failed' ? (
            <button type="button" className="publish-retry" onClick={() => void retryPush()} title="Bấm để push lại">
              <AlertTriangle size={14} />
              <span>{publishLabel}</span>
              <RefreshCw size={13} />
            </button>
          ) : (
            <div className="publish-line">
              {publishing.phase === 'done' && <Check size={14} />}
              {(publishing.phase === 'pushing' || publishing.phase === 'creating' || publishing.phase === 'cloning') && (
                <Spinner size={13} />
              )}
              {publishing.phase === 'noToken' && <Github size={14} />}
              <span>{publishLabel}</span>
            </div>
          )}
          {publishing.phase === 'failed' && <div className="publish-detail">{publishing.detail}</div>}
          {publishing.phase === 'noToken' && (
            <button
              type="button"
              className="btn small"
              onClick={() => openModal({ kind: 'github' })}
            >
              Thiết lập token
            </button>
          )}
        </div>
      )}

      {!isRepo ? (
        <div className="git-empty">
          <div className="git-empty-art">
            <GitPullRequestArrow size={26} />
          </div>
          <h4>Dự án chưa dùng Git</h4>
          <p>
            Khởi tạo repository để theo dõi thay đổi, xem diff, commit và push source lên GitHub. File{' '}
            <code>.claude-project.json</code> luôn được loại trừ cục bộ, không commit.
          </p>
          <button type="button" className="btn primary block" disabled={!!busy} onClick={handleInit}>
            {busy === 'Khởi tạo Git' ? <Spinner size={13} /> : <GitBranch size={14} />}
            Khởi tạo Git (nhánh main)
          </button>
          <button
            type="button"
            className="btn block"
            onClick={() => openModal({ kind: 'github' })}
            title="Tạo repo mới hoặc chọn repo có sẵn để clone"
          >
            <Github size={14} />
            Tạo / chọn repo trên GitHub
          </button>
          <small className="git-hint">
            Muốn clone repo có sẵn? Hãy tạo dự án mới (thư mục trống) rồi mở GitHub → “Clone repo về project”.
          </small>
        </div>
      ) : (
        <>
          <div className="git-card">
            <div className="git-card-row">
              <GitBranch size={14} className="ico-blue" />
              <div className="git-card-main">
                <div className="git-branch-line">
                  <strong title={currentBranch}>{currentBranch || (status.detached ? 'HEAD tách rời' : '—')}</strong>
                  {status.ahead > 0 && <span className="pill up">↑{status.ahead}</span>}
                  {status.behind > 0 && <span className="pill down">↓{status.behind}</span>}
                </div>
                <small>
                  {status.upstream ? `Theo dõi ${status.upstream}` : 'Chưa có nhánh upstream'}
                  {!status.head_exists ? ' · chưa có commit' : ''}
                </small>
              </div>
            </div>
            <div className="git-card-row">
              <Link2 size={14} className={status.has_remote ? 'ico-green' : 'ico-slate'} />
              <div className="git-card-main">
                {status.has_remote ? (
                  <>
                    <strong className="git-remote" title={status.remote_url ?? ''}>
                      {status.remote_web_url ?? status.remote_url}
                    </strong>
                    <small>Remote “origin”</small>
                  </>
                ) : (
                  <>
                    <strong>Chưa có remote “origin”</strong>
                    <small>Liên kết repo GitHub để push.</small>
                  </>
                )}
              </div>
            </div>
            {!status.has_remote && (
              <button
                type="button"
                className="btn small block"
                onClick={() => openModal({ kind: 'github' })}
              >
                <Github size={13} /> Tạo / chọn repo trên GitHub
              </button>
            )}
            {!hasToken && (
              <button
                type="button"
                className="git-token-warn"
                onClick={() => openModal({ kind: 'github' })}
                title="Mở GitHub để thêm fine-grained PAT"
              >
                <AlertTriangle size={13} />
                <span>{MSG_NO_GITHUB_TOKEN}</span>
              </button>
            )}
          </div>

          <div className="git-section-head">
            <span>
              Thay đổi <b>{counts.total}</b>
            </span>
            <small>
              {counts.staged} staged · {counts.unstaged} chưa stage
            </small>
          </div>

          {counts.conflicts > 0 && (
            <div className="git-conflict-warn">
              <AlertTriangle size={13} /> Có {counts.conflicts} file xung đột merge. Hãy xử lý trong editor rồi commit.
            </div>
          )}

          <div className="git-files">
            {status.files.length === 0 && (
              <div className="git-clean">
                <Check size={14} /> Working tree sạch — không có thay đổi nào.
              </div>
            )}
            {status.files.map((file) => {
              const badge = badgeFor(file);
              const deleted = badge.letter === 'D';
              return (
                <div key={`${file.path}:${file.index_status}${file.worktree_status}`} className="git-file-row">
                  <span className={cx('git-badge', badge.cls)} title={badge.title}>
                    {badge.letter}
                  </span>
                  <button
                    type="button"
                    className="git-file-path"
                    title={`${file.path}${file.orig_path ? ` (từ ${file.orig_path})` : ''}\nBấm để xem diff so với HEAD`}
                    onClick={() => void openGitDiff(file.orig_path ?? file.path)}
                  >
                    <span className="git-file-name">{file.path}</span>
                    {file.orig_path && <span className="git-file-orig">← {file.orig_path}</span>}
                  </button>
                  <button
                    type="button"
                    className="icon-btn tiny"
                    title="Xem diff so với HEAD"
                    onClick={() => void openGitDiff(file.orig_path ?? file.path)}
                  >
                    <FileDiff size={13} />
                  </button>
                  {!deleted && (
                    <button
                      type="button"
                      className="icon-btn tiny"
                      title="Mở file trong editor"
                      onClick={() => void openFile(file.path)}
                    >
                      <FileText size={13} />
                    </button>
                  )}
                </div>
              );
            })}
          </div>

          <div className="git-actions">
            <button
              type="button"
              className="btn small"
              disabled={!!busy}
              onClick={handlePull}
              title="Kéo thay đổi mới nhất từ remote"
            >
              {busy === 'Pull' ? <Spinner size={12} /> : <ArrowDownToLine size={13} />} Pull
            </button>
            <button
              type="button"
              className={cx('btn small primary')}
              disabled={!status.has_remote || publishing.phase === 'pushing' || !!busy}
              onClick={() => void pushActive()}
              onContextMenu={(e) => {
                e.preventDefault();
                const id = useDesk.getState().activeProjectId;
                if (!id || !hasToken) return;
                useDesk.getState().askConfirm({
                  title: 'Đồng bộ 1:1 lên GitHub?',
                  message:
                    'GitHub sẽ giống hệt source trên máy (trừ .git và file trong .gitignore). File chỉ có trên GitHub sẽ bị gỡ, nhưng vẫn còn trong lịch sử commit.',
                  confirmLabel: 'Đồng bộ 1:1',
                  danger: true,
                  onConfirm: async () => {
                    try {
                      await invoke('git_push_mirror', { projectId: id });
                      useDesk.getState().toast('success', 'Đã đồng bộ 1:1 lên GitHub.');
                    } catch (error) {
                      useDesk.getState().toast('error', errorMessage(error));
                    }
                    await useDesk.getState().refreshGit(id);
                  },
                });
              }}
              title={
                !hasToken
                  ? MSG_NO_GITHUB_TOKEN
                  : status.has_remote
                    ? 'Push nhánh hiện tại. Chuột phải: Đồng bộ 1:1'
                    : 'Chưa có remote origin'
              }
            >
              {publishing.phase === 'pushing' ? <Spinner size={12} /> : <ArrowUpFromLine size={13} />} Push
            </button>
          </div>

          <div className="git-card">
            <div className="git-subtitle">
              <GitCommitHorizontal size={14} /> Commit
            </div>
            <textarea
              className="git-commit-msg"
              value={commitMessage}
              onChange={(e) => setCommitMessage(e.target.value)}
              placeholder="Nội dung commit (vd: Thêm trang đăng nhập)"
              rows={2}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
                  e.preventDefault();
                  void handleCommit();
                }
              }}
            />
            <label className="check-line">
              <input
                type="checkbox"
                checked={stageAll}
                onChange={(e) => setStageAll(e.target.checked)}
              />
              <span>Stage tất cả thay đổi trước khi commit</span>
            </label>
            {!stageAll && counts.staged === 0 && counts.total > 0 && (
              <div className="git-mini-note">
                Chưa có file nào được stage. Hãy tick “Stage tất cả” hoặc stage bằng terminal.
              </div>
            )}
            <button
              type="button"
              className="btn small primary block"
              disabled={!!busy || !commitMessage.trim()}
              onClick={() => void handleCommit()}
            >
              {busy === 'Commit' ? <Spinner size={12} /> : <GitCommitHorizontal size={13} />}
              Commit {counts.total > 0 ? `(${stageAll ? counts.total : counts.staged} file)` : ''}
            </button>
          </div>

          <div className="git-card">
            <div className="git-subtitle">
              <GitBranch size={14} /> Nhánh
            </div>
            <div className="git-branch-select">
              <select
                value={branches.some((b) => b.name === currentBranch) ? currentBranch : ''}
                onChange={(e) => void handleCheckout(e.target.value)}
                disabled={!!busy || branches.length === 0}
                title="Chuyển nhánh"
              >
                {!branches.some((b) => b.name === currentBranch) && (
                  <option value="">{currentBranch ? `(hiện tại: ${currentBranch})` : '— chọn nhánh —'}</option>
                )}
                {branches.map((b) => (
                  <option key={b.name} value={b.name}>
                    {b.current ? '● ' : ''}
                    {b.name}
                  </option>
                ))}
              </select>
              <ChevronDown size={13} className="select-caret" />
            </div>
            <div className="git-new-branch">
              <input
                value={newBranch}
                onChange={(e) => setNewBranch(e.target.value)}
                placeholder="vd: feature/login"
                spellCheck={false}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    void handleCreateBranch();
                  }
                }}
              />
              <button
                type="button"
                className="btn small"
                disabled={!!busy || !newBranch.trim()}
                onClick={() => void handleCreateBranch()}
              >
                {busy?.startsWith('Tạo nhánh') ? <Spinner size={12} /> : <Plus size={13} />} Tạo & chuyển
              </button>
            </div>
            <small className="git-hint">
              Tạo nhánh mới sẽ chuyển ngay sang nhánh đó (git checkout -b). Nhánh chưa có upstream sẽ được push với -u.
            </small>
          </div>

          {output && (
            <details className="git-output" open={!output.ok}>
              <summary>
                {output.ok ? 'Kết quả thao tác gần nhất' : 'Lỗi thao tác gần nhất'}
              </summary>
              <pre className={output.ok ? '' : 'error'}>{output.text}</pre>
            </details>
          )}
        </>
      )}
    </div>
  );
}
