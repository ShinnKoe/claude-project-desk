import { invoke } from '@tauri-apps/api/core';
import { FolderOpen } from 'lucide-react';
import { pickFolder } from '../api';
import { useDesk } from '../store';
import { errorMessage } from '../utils';

export function SystemSettings() {
  const settings = useDesk((s) => s.settings);
  const toast = useDesk((s) => s.toast);
  const current = {
    openLastProject: !!settings.open_last_project,
    autoOpenClaude: settings.auto_open_claude !== false,
    projectsFolder: settings.projects_folder ?? null,
  };

  const save = async (change: Partial<typeof current>) => {
    try {
      const next = await invoke<typeof settings>('set_system_settings', { ...current, ...change });
      useDesk.setState({ settings: next });
    } catch (error) {
      toast('error', errorMessage(error));
    }
  };

  const choose = async () => {
    const folder = await pickFolder('Chọn thư mục chứa các dự án');
    if (folder) await save({ projectsFolder: folder });
  };

  return (
    <section className="system-settings">
      <label>
        <input
          type="checkbox"
          checked={current.openLastProject}
          onChange={(e) => void save({ openLastProject: e.target.checked })}
        />
        Tự vào dự án gần nhất khi mở app
      </label>
      <label>
        <input
          type="checkbox"
          checked={current.autoOpenClaude}
          onChange={(e) => void save({ autoOpenClaude: e.target.checked })}
        />
        Tự mở khung Claude khi mở app
      </label>
      <div>
        <strong>Thư mục chứa dự án</strong>
        <p className="field-hint">{current.projectsFolder ?? 'Chưa đặt: chọn thư mục mỗi lần tạo dự án.'}</p>
        <div className="row-actions">
          <button type="button" className="btn small" onClick={() => void choose()}>
            <FolderOpen size={13} /> Chọn thư mục
          </button>
          {current.projectsFolder && (
            <button type="button" className="btn small ghost" onClick={() => void save({ projectsFolder: null })}>
              Bỏ đặt
            </button>
          )}
        </div>
      </div>
    </section>
  );
}
