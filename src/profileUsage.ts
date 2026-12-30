/** Ghi mốc lần cuối mỗi hồ sơ Claude được dùng (lưu trên máy này). */
import { selectActiveProject, useDesk } from './store';

const KEY = 'cpd-profile-last-used';

export function lastUsed(): Record<string, number> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}');
  } catch {
    return {};
  }
}

const touch = (id: string) => localStorage.setItem(KEY, JSON.stringify({ ...lastUsed(), [id]: Date.now() }));

const current = () => {
  const s = useDesk.getState();
  return s.showClaude ? selectActiveProject(s)?.active_profile_id ?? null : null;
};

let previous: string | null = null;
// Đổi hồ sơ/dự án hoặc ẩn Claude: hồ sơ cũ vừa ngừng được dùng.
useDesk.subscribe(() => {
  const now = current();
  if (now === previous) return;
  if (previous) touch(previous);
  previous = now;
});
// Nhịp 30 giây để mốc vẫn đúng khi tắt app đột ngột.
window.setInterval(() => {
  if (previous) touch(previous);
}, 30_000);
