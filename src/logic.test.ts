import { describe, expect, it } from 'vitest';
import {
  MSG_CLONE_REPO,
  MSG_DONE,
  MSG_NO_GITHUB_TOKEN,
  MSG_PUSH_FAILED,
  msgPushing,
  publishStatusLabel,
  repoNameFromRemote,
  selectActiveTabs,
  selectPendingDownloads,
  useDesk,
  type PublishState,
} from './store';
import type { DownloadRecord } from './types';
import {
  baseName,
  cx,
  dirName,
  errorMessage,
  extName,
  formatBytes,
  initials,
  isConflictError,
  languageForPath,
  languageLabel,
  slugifyRepoName,
  stripConflictPrefix,
} from './utils';

describe('publishStatusLabel — trạng thái Git/GitHub chính xác', () => {
  it('idle không hiển thị nhãn', () => {
    expect(publishStatusLabel({ phase: 'idle' }, null)).toBeNull();
    expect(publishStatusLabel({ phase: 'idle' }, 'p1')).toBeNull();
  });

  it('cloning hiển thị "Clone repo về project"', () => {
    expect(publishStatusLabel({ phase: 'cloning', repoName: 'demo' }, 'p1')).toBe(MSG_CLONE_REPO);
    expect(MSG_CLONE_REPO).toBe('Clone repo về project');
  });

  it('pushing hiển thị "Đang push source lên repo {name}"', () => {
    const state: PublishState = { phase: 'pushing', repoName: 'my-repo' };
    expect(publishStatusLabel(state, 'p1')).toBe(msgPushing('my-repo'));
    expect(msgPushing('my-repo')).toBe('Đang push source lên repo my-repo');
  });

  it('done chỉ hiện "Hoàn thành" cho đúng dự án đang mở', () => {
    const state: PublishState = { phase: 'done', repoName: 'demo', projectId: 'p1' };
    expect(publishStatusLabel(state, 'p1')).toBe(MSG_DONE);
    expect(MSG_DONE).toBe('Hoàn thành');
    expect(publishStatusLabel(state, 'p2')).toBeNull();
  });

  it('failed chỉ hiện "Thất bại, bấm để push lại" cho đúng dự án đang mở', () => {
    const state: PublishState = { phase: 'failed', repoName: 'demo', projectId: 'p1', detail: 'mạng lỗi' };
    expect(publishStatusLabel(state, 'p1')).toBe(MSG_PUSH_FAILED);
    expect(MSG_PUSH_FAILED).toBe('Thất bại, bấm để push lại');
    expect(publishStatusLabel(state, 'p2')).toBeNull();
  });

  it('noToken hiển thị "Chưa thiết lập token tài khoản GitHub"', () => {
    expect(publishStatusLabel({ phase: 'noToken' }, 'p1')).toBe(MSG_NO_GITHUB_TOKEN);
    expect(MSG_NO_GITHUB_TOKEN).toBe('Chưa thiết lập token tài khoản GitHub');
  });
});

describe('selector Zustand — tham chiếu ổn định (tránh vòng lặp useSyncExternalStore)', () => {
  const dl = (id: string, status: DownloadRecord['status'], applied_at: string | null): DownloadRecord =>
    ({
      id,
      project_id: 'p1',
      project_name: 'Demo',
      kind: 'download',
      original_name: `${id}.zip`,
      stored_path: `C:/data/${id}.zip`,
      size: 1,
      status,
      error: null,
      created_at: '2026-12-27T00:00:00Z',
      completed_at: '2026-12-27T00:00:00Z',
      applied_at,
      last_backup_id: null,
    }) as DownloadRecord;

  it('selectActiveTabs trả cùng một mảng rỗng khi dự án chưa có tab', () => {
    useDesk.setState({ activeProjectId: 'p1', tabsByProject: {} });
    const state = useDesk.getState();
    expect(selectActiveTabs(state)).toBe(selectActiveTabs(state));
    expect(selectActiveTabs(state)).toHaveLength(0);
  });

  it('selectPendingDownloads ổn định theo tham chiếu downloads và lọc đúng', () => {
    const downloads = [
      dl('a', 'completed', null),
      dl('b', 'completed', '2026-12-27T01:00:00Z'),
      dl('c', 'failed', null),
      dl('d', 'pending', null),
      dl('e', 'completed', null),
    ];
    useDesk.setState({ downloads });
    const state = useDesk.getState();
    const first = selectPendingDownloads(state);
    const second = selectPendingDownloads(state);
    expect(first).toBe(second);
    expect(first.map((d) => d.id)).toEqual(['a', 'e']);

    useDesk.setState({ downloads: [dl('x', 'completed', null)] });
    const next = selectPendingDownloads(useDesk.getState());
    expect(next).not.toBe(first);
    expect(next.map((d) => d.id)).toEqual(['x']);
  });
});

describe('repoNameFromRemote', () => {
  it('lấy tên repo từ URL https và bỏ .git', () => {
    expect(repoNameFromRemote('https://github.com/acme/demo-app.git')).toBe('demo-app');
    expect(repoNameFromRemote('https://github.com/acme/demo-app')).toBe('demo-app');
    expect(repoNameFromRemote('https://github.com/acme/demo-app/')).toBe('demo-app');
  });

  it('lấy tên repo từ dạng SSH', () => {
    expect(repoNameFromRemote('git@github.com:acme/demo-app.git')).toBe('demo-app');
  });

  it('trả về null với URL rỗng hoặc chỉ dấu phân cách', () => {
    expect(repoNameFromRemote(null)).toBeNull();
    expect(repoNameFromRemote('')).toBeNull();
    expect(repoNameFromRemote('https://github.com/')).toBeNull();
  });
});

describe('formatBytes', () => {
  it('định dạng các mốc cơ bản', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(-5)).toBe('0 B');
    expect(formatBytes(Number.NaN)).toBe('0 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1024)).toBe('1.00 KB');
    expect(formatBytes(10 * 1024)).toBe('10.0 KB');
    expect(formatBytes(250 * 1024)).toBe('250 KB');
    expect(formatBytes(1024 * 1024)).toBe('1.00 MB');
  });
});

describe('đường dẫn + ngôn ngữ', () => {
  it('baseName / dirName / extName hiểu cả dấu / và \\', () => {
    expect(baseName('src/components/App.tsx')).toBe('App.tsx');
    expect(baseName('src\\components\\App.tsx')).toBe('App.tsx');
    expect(dirName('src/components/App.tsx')).toBe('src/components');
    expect(dirName('README.md')).toBe('README.md');
    expect(extName('src/App.TSX')).toBe('tsx');
    expect(extName('Dockerfile')).toBe('');
  });

  it('languageForPath + languageLabel', () => {
    expect(languageForPath('src/App.tsx')).toBe('typescript');
    expect(languageForPath('Cargo.toml')).toBe('ini');
    expect(languageForPath('Dockerfile')).toBe('dockerfile');
    expect(languageForPath('notes.unknown')).toBe('plaintext');
    expect(languageLabel('main.rs')).toBe('Rust');
    expect(languageLabel('README.md')).toBe('Markdown');
  });

  it('slugifyRepoName bỏ dấu tiếng Việt và ký tự lạ', () => {
    expect(slugifyRepoName('Đồ án Claude Project Desk')).toBe('do-an-claude-project-desk');
    expect(slugifyRepoName('  --Hello, World!--  ')).toBe('hello-world');
    expect(slugifyRepoName('***')).toBe('claude-project');
    expect(slugifyRepoName('a'.repeat(120)).length).toBe(80);
  });
});

describe('tiện ích khác', () => {
  it('initials', () => {
    expect(initials('Claude Project Desk')).toBe('CP');
    expect(initials('demo')).toBe('DE');
    expect(initials('   ')).toBe('?');
  });

  it('errorMessage + prefix CONFLICT', () => {
    expect(errorMessage('lỗi text')).toBe('lỗi text');
    expect(errorMessage(new Error('lỗi mạng'))).toBe('lỗi mạng');
    expect(errorMessage({ message: 'đối tượng lỗi' })).toBe('đối tượng lỗi');
    expect(errorMessage(404)).toBe('404');
    expect(isConflictError('CONFLICT: file đã đổi')).toBe(true);
    expect(isConflictError('CONFIRM_REQUIRED: abc')).toBe(true);
    expect(isConflictError('lỗi thường')).toBe(false);
    expect(stripConflictPrefix('CONFLICT: file đã đổi')).toBe('file đã đổi');
    expect(stripConflictPrefix('CONFIRM_REQUIRED: abc')).toBe('abc');
    expect(stripConflictPrefix('khác')).toBe('khác');
  });

  it('cx lọc giá trị giả', () => {
    expect(cx('a', false, undefined, 'b', null, '')).toBe('a b');
  });
});
