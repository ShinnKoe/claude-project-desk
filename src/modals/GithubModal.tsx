import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  Check,
  Copy,
  DownloadCloud,
  Eye,
  EyeOff,
  GitBranch,
  Github,
  Globe,
  KeyRound,
  Link2,
  Lock,
  Plus,
  RefreshCw,
  Trash2,
  UserCheck,
  Users,
} from 'lucide-react';
import {
  apiGithubAddAccount,
  apiGithubFetchIdentity,
  apiGithubSetIdentity,
  apiGithubListRepos,
  apiGithubRemoveAccount,
  apiGithubSetActiveAccount,
  copyToClipboard,
} from '../api';
import {
  MSG_NO_GITHUB_TOKEN,
  publishStatusLabel,
  repoNameFromRemote,
  selectActiveGit,
  selectActiveProject,
  useDesk,
} from '../store';
import type { GithubAccount, RepoInfo } from '../types';
import { cx, errorMessage, formatDateTime, slugifyRepoName } from '../utils';
import { Modal, Notice, Spinner } from '../components/Modal';

const TOKEN_URL = 'https://github.com/settings/personal-access-tokens/new';

type Tab = 'accounts' | 'repos';

function CommitIdentity({ account }: { account: GithubAccount }) {
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const toast = useDesk((s) => s.toast);
  const fallbackEmail = `${account.github_id}+${account.login}@users.noreply.github.com`;
  const [name, setName] = useState(account.commit_name ?? account.login);
  const [email, setEmail] = useState(account.commit_email ?? fallbackEmail);
  const [busy, setBusy] = useState(false);

  const run = async (task: () => Promise<void>) => {
    setBusy(true);
    try {
      await task();
    } catch (err) {
      toast('error', errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="field-row">
      <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Tên commit" spellCheck={false} />
      <input value={email} onChange={(e) => setEmail(e.target.value)} placeholder="Email commit" spellCheck={false} />
      <button
        type="button"
        className="btn small"
        disabled={busy}
        title="Điền tên và email theo token của tài khoản này"
        onClick={() =>
          void run(async () => {
            const [n, e] = await apiGithubFetchIdentity(account.id);
            setName(n);
            setEmail(e);
          })
        }
      >
        Lấy từ token
      </button>
      <button
        type="button"
        className="btn small primary"
        disabled={busy}
        onClick={() =>
          void run(async () => {
            await apiGithubSetIdentity(account.id, name, email);
            await refreshBootstrap();
            toast('success', 'Đã lưu tên và email commit.');
          })
        }
      >
        Lưu
      </button>
    </div>
  );
}

export function GithubModal({ onClose }: { onClose: () => void }) {
  const github = useDesk((s) => s.github);
  const project = useDesk(selectActiveProject);
  const git = useDesk(selectActiveGit);
  const publishing = useDesk((s) => s.publishing);
  const refreshBootstrap = useDesk((s) => s.refreshBootstrap);
  const refreshGit = useDesk((s) => s.refreshGit);
  const cloneRepo = useDesk((s) => s.cloneRepo);
  const createRepoAndPush = useDesk((s) => s.createRepoAndPush);
  const linkRemoteAndPush = useDesk((s) => s.linkRemoteAndPush);
  const retryPush = useDesk((s) => s.retryPush);
  const log = useDesk((s) => s.log);
  const toast = useDesk((s) => s.toast);
  const askConfirm = useDesk((s) => s.askConfirm);

  const hasToken = !!github.active_account_id;
  const activeAccount = github.accounts.find((a) => a.id === github.active_account_id) ?? null;
  const activeIdRef = github.active_account_id;

  const [tab, setTab] = useState<Tab>(hasToken ? 'repos' : 'accounts');
  const [token, setToken] = useState('');
  const [showToken, setShowToken] = useState(false);
  const [accountBusy, setAccountBusy] = useState<string | null>(null);
  const [accountError, setAccountError] = useState<string | null>(null);

  const [repos, setRepos] = useState<RepoInfo[] | null>(null);
  const [reposLoading, setReposLoading] = useState(false);
  const [reposError, setReposError] = useState<string | null>(null);
  const [repoFilter, setRepoFilter] = useState('');
  const [cloneBusy, setCloneBusy] = useState<string | null>(null);
  const [manualUrl, setManualUrl] = useState('');

  const [createName, setCreateName] = useState(project ? slugifyRepoName(project.name) : 'claude-project');
  const [createPrivate, setCreatePrivate] = useState(true);
  const [createDesc, setCreateDesc] = useState('');
  const [createError, setCreateError] = useState<string | null>(null);

  const reposSeq = useRef(0);

  const projectIsRepo = !!git?.is_repo;
  const publishBusy =
    publishing.phase === 'cloning' || publishing.phase === 'creating' || publishing.phase === 'pushing';
  const publishLabel = publishStatusLabel(publishing, project?.id ?? null);
  const singleTokenMode = github.accounts.length === 1;

  const loadRepos = useCallback(async () => {
    const seq = ++reposSeq.current;
    setReposLoading(true);
    setReposError(null);
    try {
      const list = await apiGithubListRepos();
      if (seq !== reposSeq.current) return;
      setRepos(list);
    } catch (err) {
      if (seq !== reposSeq.current) return;
      const message = errorMessage(err);
      setReposError(message);
      setRepos([]);
    } finally {
      if (seq === reposSeq.current) setReposLoading(false);
    }
  }, []);

  // Đổi tài khoản đang dùng -> danh sách repo phải tải lại theo token mới.
  useEffect(() => {
    setRepos(null);
    setReposError(null);
    setRepoFilter('');
  }, [activeIdRef]);

  useEffect(() => {
    if (tab !== 'repos' || !hasToken) return;
    if (repos === null && !reposLoading && !reposError) void loadRepos();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, hasToken, repos, activeIdRef]);

  useEffect(() => {
    if (hasToken && tab === 'accounts' && repos === null) {
      // người dùng vừa thêm token: không tự chuyển tab, họ có thể bấm sang tab Repository
    }
  }, [hasToken, tab, repos]);

  const addAccount = async () => {
    const raw = token.trim();
    if (!raw) {
      setAccountError('Dán fine-grained personal access token vào ô trên.');
      return;
    }
    if (accountBusy) return;
    setAccountBusy('add');
    setAccountError(null);
    try {
      const result = await apiGithubAddAccount(raw);
      // Không giữ token trong state lâu hơn cần thiết.
      setToken('');
      setShowToken(false);
      await refreshBootstrap();
      const added = result.accounts.find((a) => a.id === result.active_account_id) ?? result.accounts[result.accounts.length - 1];
      log('ok', `Đã kết nối tài khoản GitHub “${added?.login ?? 'không rõ'}” (token lưu trong Windows Credential Manager).`);
      toast('success', `Đã kết nối GitHub: ${added?.login ?? ''}`);
      setTab('repos');
    } catch (err) {
      const message = errorMessage(err);
      setAccountError(message);
      toast('error', message);
    } finally {
      setAccountBusy(null);
    }
  };

  const switchAccount = async (accountId: string, login: string) => {
    if (accountBusy) return;
    setAccountBusy(`use-${accountId}`);
    setAccountError(null);
    try {
      await apiGithubSetActiveAccount(accountId);
      await refreshBootstrap();
      log('info', `Chuyển tài khoản GitHub đang dùng sang “${login}”.`);
      toast('success', `Đang dùng tài khoản GitHub ${login}.`);
    } catch (err) {
      const message = errorMessage(err);
      setAccountError(message);
      toast('error', message);
    } finally {
      setAccountBusy(null);
    }
  };

  const removeAccount = (accountId: string, login: string) => {
    askConfirm({
      title: `Xóa tài khoản GitHub “${login}”?`,
      message:
        'Token của tài khoản này sẽ bị xóa khỏi Windows Credential Manager. Các tài khoản khác và file source không bị ảnh hưởng.',
      confirmLabel: 'Xóa tài khoản',
      danger: true,
      onConfirm: async () => {
        setAccountBusy(`remove-${accountId}`);
        setAccountError(null);
        try {
          await apiGithubRemoveAccount(accountId);
          await refreshBootstrap();
          log('ok', `Đã xóa tài khoản GitHub “${login}” khỏi ứng dụng.`);
          toast('success', `Đã xóa tài khoản GitHub ${login}.`);
        } catch (err) {
          const message = errorMessage(err);
          setAccountError(message);
          toast('error', message);
        } finally {
          setAccountBusy(null);
        }
      },
    });
  };

  const handleCreateRepo = async () => {
    if (!project) {
      toast('warn', 'Hãy chọn một dự án trước.');
      return;
    }
    const name = createName.trim();
    if (!name) {
      setCreateError('Nhập tên repository (chữ, số, dấu chấm, gạch ngang, gạch dưới).');
      return;
    }
    setCreateError(null);
    await createRepoAndPush(name, createPrivate, createDesc);
  };

  const handleClone = async (repoUrl: string, fullName: string, key: string) => {
    if (!project) {
      toast('warn', 'Hãy chọn một dự án trước.');
      return;
    }
    const url = repoUrl.trim();
    if (!/^https:\/\/github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+(\.git)?\/?$/i.test(url)) {
      toast('error', 'Link repo phải có dạng https://github.com/<chủ>/<tên-repo>.git');
      return;
    }
    if (projectIsRepo) {
      toast('warn', 'Dự án đã có repository Git. Hãy dùng “Gắn origin & push” nếu muốn đổi remote.');
      return;
    }
    setCloneBusy(key);
    try {
      await cloneRepo(project.id, url, fullName);
    } finally {
      setCloneBusy(null);
    }
  };

  const handleLinkExisting = async (repoUrl: string, repoName: string) => {
    if (!project) {
      toast('warn', 'Hãy chọn một dự án trước.');
      return;
    }
    const url = repoUrl.trim();
    if (!/^https:\/\/github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+(\.git)?\/?$/i.test(url)) {
      toast('error', 'Link repo phải có dạng https://github.com/<chủ>/<tên-repo>.git');
      return;
    }
    await linkRemoteAndPush(url, repoName);
  };

  const filteredRepos = useMemo(() => {
    const list = repos ?? [];
    const q = repoFilter.trim().toLowerCase();
    const filtered = q
      ? list.filter((r) => r.full_name.toLowerCase().includes(q) || (r.description ?? '').toLowerCase().includes(q))
      : list;
    return [...filtered].sort((a, b) => {
      const aOwn = activeAccount ? a.owner.toLowerCase() === activeAccount.login.toLowerCase() : false;
      const bOwn = activeAccount ? b.owner.toLowerCase() === activeAccount.login.toLowerCase() : false;
      if (aOwn !== bOwn) return aOwn ? -1 : 1;
      return b.id - a.id;
    });
  }, [repos, repoFilter, activeAccount]);

  const manualName = repoNameFromRemote(manualUrl.trim()) ?? manualUrl.trim();

  return (
    <Modal
      title="GitHub"
      subtitle="Fine-grained PAT · nhiều tài khoản · tạo / chọn repo · clone · push source"
      icon={<Github size={18} />}
      onClose={onClose}
      width={820}
      className="github-modal"
      footer={
        <>
          <span className="footer-note">
            Token chỉ nằm trong Windows Credential Manager — không ghi ra file, không hiện lại sau khi lưu.
          </span>
          <button type="button" className="btn primary" onClick={onClose}>
            Đóng
          </button>
        </>
      }
    >
      <div className="gh-tabs">
        <button
          type="button"
          className={cx('gh-tab', tab === 'accounts' && 'active')}
          onClick={() => setTab('accounts')}
        >
          <Users size={14} /> Tài khoản
          <span className="badge">{github.accounts.length}</span>
        </button>
        <button
          type="button"
          className={cx('gh-tab', tab === 'repos' && 'active')}
          onClick={() => setTab('repos')}
        >
          <Github size={14} /> Repository &amp; Push
          {hasToken && activeAccount && <span className="badge accent">{activeAccount.login}</span>}
        </button>
      </div>

      {tab === 'accounts' ? (
        <div className="stack">
          {accountError && <Notice kind="error">{accountError}</Notice>}

          <section>
            <h3 className="section-title">
              <KeyRound size={15} /> Thêm tài khoản bằng fine-grained personal access token
            </h3>
            <ol className="gh-steps">
              <li>
                <span>
                  Mở trang tạo token (sao chép link, mở bằng trình duyệt của bạn):
                  <span className="copy-line">
                    <code className="selectable">{TOKEN_URL}</code>
                    <button
                      type="button"
                      className="icon-btn tiny"
                      title="Sao chép link tạo token"
                      onClick={() => {
                        void copyToClipboard(TOKEN_URL)
                          .then(() => toast('success', 'Đã sao chép link tạo fine-grained token.'))
                          .catch((err) => toast('error', errorMessage(err)));
                      }}
                    >
                      <Copy size={12} />
                    </button>
                  </span>
                </span>
              </li>
              <li>
                <b>Repository access:</b> chọn <i>All repositories</i> hoặc chọn đúng repo bạn cần clone / push.
              </li>
              <li>
                <b>Repository permissions:</b> <code>Contents: Read and write</code> (bắt buộc để clone/push),{' '}
                <code>Administration: Read and write</code> (chỉ cần khi muốn tạo repo mới từ ứng dụng).{' '}
                <code>Metadata: Read</code> được GitHub tự bật.
              </li>
              <li>
                Tạo token (<code>github_pat_…</code>) rồi dán vào ô dưới đây. Ứng dụng kiểm tra token bằng API{' '}
                <code>GET /user</code> trước khi lưu.
              </li>
            </ol>
            <div className="field-row token-row">
              <div className="password-input">
                <input
                  type={showToken ? 'text' : 'password'}
                  value={token}
                  onChange={(e) => setToken(e.target.value)}
                  placeholder="github_pat_…"
                  spellCheck={false}
                  autoComplete="off"
                  disabled={accountBusy === 'add'}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      void addAccount();
                    }
                  }}
                />
                <button
                  type="button"
                  className="icon-btn"
                  onClick={() => setShowToken((v) => !v)}
                  title={showToken ? 'Ẩn token' : 'Hiện token'}
                >
                  {showToken ? <EyeOff size={15} /> : <Eye size={15} />}
                </button>
              </div>
              <button
                type="button"
                className="btn primary"
                disabled={accountBusy === 'add' || !token.trim()}
                onClick={() => void addAccount()}
              >
                {accountBusy === 'add' ? <Spinner size={13} /> : <Plus size={14} />} Kết nối tài khoản
              </button>
            </div>
          </section>

          <section>
            <h3 className="section-title">Tài khoản đã lưu trên máy này</h3>
            {github.accounts.length === 0 && (
              <Notice kind="warn">Chưa có tài khoản GitHub nào. {MSG_NO_GITHUB_TOKEN}.</Notice>
            )}
            <div className="gh-accounts">
              {github.accounts.map((account) => {
                const active = account.id === github.active_account_id;
                const busy = accountBusy === `use-${account.id}` || accountBusy === `remove-${account.id}`;
                return (
                  <div key={account.id}>
                  <div className={cx('gh-account', active && 'active')}>
                    <div className="gh-avatar">{account.login.slice(0, 1).toUpperCase()}</div>
                    <div className="gh-account-info">
                      <div className="profile-name-line">
                        <strong>{account.login}</strong>
                        {active && (
                          <span className="badge accent">
                            <Check size={10} /> Đang dùng
                          </span>
                        )}
                      </div>
                      <small>
                        {account.name ? `${account.name} · ` : ''}
                        GitHub ID {account.github_id} · thêm lúc {formatDateTime(account.created_at)}
                      </small>
                    </div>
                    <div className="gh-account-actions">
                      {!active && (
                        <button
                          type="button"
                          className="btn small primary"
                          disabled={!!accountBusy}
                          onClick={() => void switchAccount(account.id, account.login)}
                        >
                          {accountBusy === `use-${account.id}` ? <Spinner size={12} /> : <UserCheck size={13} />} Dùng
                          tài khoản này
                        </button>
                      )}
                      <button
                        type="button"
                        className="icon-btn danger"
                        disabled={!!accountBusy}
                        onClick={() => removeAccount(account.id, account.login)}
                        title="Xóa token khỏi Windows Credential Manager"
                      >
                        {accountBusy === `remove-${account.id}` ? <Spinner size={13} /> : <Trash2 size={14} />}
                      </button>
                    </div>
                  </div>
                  <CommitIdentity account={account} />
                  </div>
                );
              })}
            </div>
            <span className="field-hint">
              Khi có nhiều tài khoản, tài khoản “Đang dùng” quyết định token cho mọi thao tác GitHub/Git (clone, push,
              tạo repo, liệt kê repo). Đổi tài khoản chỉ cần bấm “Dùng tài khoản này”.
            </span>
          </section>
        </div>
      ) : (
        <div className="stack">
          {!project && <Notice kind="warn">Hãy chọn hoặc tạo một dự án trước khi thao tác với repository.</Notice>}

          {!hasToken && (
            <Notice kind="warn">
              <AlertTriangle size={14} /> <b>{MSG_NO_GITHUB_TOKEN}</b>. Hãy thêm fine-grained PAT ở tab “Tài khoản”
              trước khi tạo repo, liệt kê repo tư nhân hay push.
              <div className="notice-actions">
                <button type="button" className="btn small primary" onClick={() => setTab('accounts')}>
                  <KeyRound size={13} /> Thêm token
                </button>
              </div>
            </Notice>
          )}

          {project && (
            <div className="gh-project">
              <div>
                <span className="gh-project-label">Dự án hiện tại</span>
                <strong>{project.name}</strong>
                <code title={project.source_path}>{project.source_path}</code>
              </div>
              <div className="gh-project-git">
                {projectIsRepo ? (
                  <>
                    <span className="badge ok">
                      <GitBranch size={11} /> {git?.branch ?? 'Git'}
                    </span>
                    <span className={cx('badge', git?.has_remote ? 'accent' : '')}>
                      {git?.has_remote ? `origin: ${git.remote_web_url ?? git.remote_url}` : 'chưa có remote'}
                    </span>
                  </>
                ) : (
                  <span className="badge">Chưa khởi tạo Git</span>
                )}
              </div>
            </div>
          )}

          {publishLabel && (
            <div className={cx('publish-banner', publishing.phase)}>
              {publishing.phase === 'failed' ? (
                <button type="button" className="publish-retry" onClick={() => void retryPush()}>
                  <AlertTriangle size={14} /> {publishLabel} <RefreshCw size={13} />
                </button>
              ) : (
                <div className="publish-line">
                  {publishing.phase === 'done' && <Check size={14} />}
                  {(publishing.phase === 'pushing' || publishing.phase === 'creating' || publishing.phase === 'cloning') && (
                    <Spinner size={13} />
                  )}
                  {(publishing.phase === 'noToken' || publishing.phase === 'cloning') && <Github size={14} />}
                  <span>{publishLabel}</span>
                </div>
              )}
              {publishing.phase === 'failed' && <div className="publish-detail">{publishing.detail}</div>}
            </div>
          )}

          <section className="gh-section">
            <h3 className="section-title">
              <Plus size={15} /> Tạo repository mới trên GitHub &amp; push source
            </h3>
            <div className="gh-create-grid">
              <label className="field">
                <span className="field-label">Tên repository</span>
                <input
                  value={createName}
                  onChange={(e) => setCreateName(e.target.value)}
                  placeholder="my-project"
                  spellCheck={false}
                  disabled={publishBusy}
                  maxLength={100}
                />
              </label>
              <label className="field">
                <span className="field-label">Mô tả (tùy chọn)</span>
                <input
                  value={createDesc}
                  onChange={(e) => setCreateDesc(e.target.value)}
                  placeholder="Mô tả ngắn cho repo"
                  disabled={publishBusy}
                  maxLength={350}
                />
              </label>
            </div>
            <label className="check-line">
              <input
                type="checkbox"
                checked={createPrivate}
                onChange={(e) => setCreatePrivate(e.target.checked)}
                disabled={publishBusy}
              />
              <span>
                Repository riêng tư (private) {createPrivate ? <Lock size={12} /> : <Globe size={12} />}
              </span>
            </label>
            {createError && <Notice kind="error">{createError}</Notice>}
            <div className="row-actions">
              <button
                type="button"
                className="btn primary"
                disabled={!project || !hasToken || publishBusy || !createName.trim()}
                onClick={() => void handleCreateRepo()}
                title={
                  !hasToken
                    ? MSG_NO_GITHUB_TOKEN
                    : 'Tạo repo mới (private hoặc public), sau đó tự khởi tạo Git, commit toàn bộ source và push lên repo'
                }
              >
                {publishBusy && (publishing.phase === 'creating' || publishing.phase === 'pushing') ? (
                  <Spinner size={13} />
                ) : (
                  <Github size={14} />
                )}
                Tạo repo &amp; push source
              </button>
              <span className="field-hint">
                Ứng dụng sẽ khởi tạo Git (nhánh <code>main</code>) nếu cần, gắn <code>origin</code> = repo vừa tạo, commit
                tất cả thay đổi và push. Nếu dự án đã có <code>origin</code>, origin sẽ được trỏ sang repo mới.
              </span>
            </div>
          </section>

          <section className="gh-section">
            <div className="gh-repos-head">
              <h3 className="section-title">
                <DownloadCloud size={15} /> Chọn repository có sẵn
              </h3>
              <div className="gh-repos-tools">
                <input
                  value={repoFilter}
                  onChange={(e) => setRepoFilter(e.target.value)}
                  placeholder="Lọc repo…"
                  spellCheck={false}
                />
                <button
                  type="button"
                  className="btn small"
                  disabled={!hasToken || reposLoading}
                  onClick={() => void loadRepos()}
                  title="Tải danh sách repo mà tài khoản đang dùng truy cập được"
                >
                  <RefreshCw size={13} className={reposLoading ? 'spin' : undefined} /> Tải danh sách repo
                </button>
              </div>
            </div>

            {!hasToken && <div className="gh-repos-placeholder">{MSG_NO_GITHUB_TOKEN}.</div>}
            {hasToken && reposLoading && repos === null && (
              <div className="gh-repos-placeholder">
                <Spinner /> Đang tải danh sách repository từ GitHub…
              </div>
            )}
            {reposError && <Notice kind="error">{reposError}</Notice>}
            {hasToken && repos !== null && (
              <div className="gh-repos">
                {filteredRepos.length === 0 && (
                  <div className="gh-repos-placeholder">
                    {repos.length === 0
                      ? 'Tài khoản chưa có repository nào (hoặc token thiếu quyền xem repo). Hãy tạo repo mới ở trên.'
                      : 'Không có repo nào khớp bộ lọc.'}
                  </div>
                )}
                {filteredRepos.slice(0, 200).map((repo) => {
                  const cloning = cloneBusy === `clone-${repo.id}`;
                  const linking = publishBusy && publishing.phase === 'pushing' && publishing.repoName === repo.name;
                  return (
                    <div key={repo.id} className="gh-repo">
                      <div className="gh-repo-top">
                        <span className={cx('gh-repo-vis', repo.private ? 'private' : 'public')}>
                          {repo.private ? <Lock size={11} /> : <Globe size={11} />}
                          {repo.private ? 'private' : 'public'}
                        </span>
                        <strong title={repo.full_name}>{repo.full_name}</strong>
                        <span className="badge">
                          <GitBranch size={10} /> {repo.default_branch}
                        </span>
                      </div>
                      {repo.description && <p className="gh-repo-desc">{repo.description}</p>}
                      <div className="gh-repo-actions">
                        <button
                          type="button"
                          className="btn small primary"
                          disabled={publishBusy || !project || projectIsRepo}
                          onClick={() => void handleClone(repo.clone_url, repo.full_name, `clone-${repo.id}`)}
                          title={
                            projectIsRepo
                              ? 'Dự án đã có repository Git — không thể clone đè'
                              : 'Clone repo này về thư mục dự án (chỉ dự án mới/chưa có file nguồn)'
                          }
                        >
                          {cloning ? <Spinner size={12} /> : <DownloadCloud size={13} />} Clone repo về project
                        </button>
                        <button
                          type="button"
                          className="btn small"
                          disabled={publishBusy || !project || !hasToken}
                          onClick={() => void handleLinkExisting(repo.clone_url, repo.name)}
                          title="Gắn repo này làm remote origin cho dự án hiện có, commit và push source lên đó"
                        >
                          {linking ? <Spinner size={12} /> : <Link2 size={13} />} Gắn origin &amp; push
                        </button>
                      </div>
                    </div>
                  );
                })}
                {filteredRepos.length > 200 && (
                  <div className="gh-repos-placeholder">Hiển thị 200 / {filteredRepos.length} repo — hãy lọc bớt.</div>
                )}
              </div>
            )}

            <div className="gh-manual">
              <span className="field-label">Hoặc nhập link repo thủ công</span>
              <div className="field-row">
                <input
                  value={manualUrl}
                  onChange={(e) => setManualUrl(e.target.value)}
                  placeholder="https://github.com/<chủ>/<tên-repo>.git"
                  spellCheck={false}
                  disabled={publishBusy}
                />
                <button
                  type="button"
                  className="btn small"
                  disabled={publishBusy || !project || !manualUrl.trim() || projectIsRepo}
                  onClick={() => void handleClone(manualUrl, manualName, 'clone-manual')}
                  title="Clone repo HTTPS này về dự án mới/chưa có file"
                >
                  {cloneBusy === 'clone-manual' ? <Spinner size={12} /> : <DownloadCloud size={13} />} Clone repo về project
                </button>
                <button
                  type="button"
                  className="btn small"
                  disabled={publishBusy || !project || !manualUrl.trim() || !hasToken}
                  onClick={() => void handleLinkExisting(manualUrl, manualName)}
                  title="Gắn link repo HTTPS này làm origin rồi commit & push"
                >
                  <Link2 size={13} /> Gắn origin &amp; push
                </button>
              </div>
              <span className="field-hint">
                Clone chỉ dùng HTTPS (không nhận link có user/mật khẩu). Clone vào dự án phải trống (ngoài{' '}
                <code>.claude-project.json</code>) — với dự án đã có source hãy dùng “Gắn origin &amp; push” hoặc tạo
                repo mới ở trên.
              </span>
            </div>
          </section>
        </div>
      )}
    </Modal>
  );
}
