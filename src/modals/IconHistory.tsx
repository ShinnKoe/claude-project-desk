import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Trash2 } from 'lucide-react';
import { Modal } from '../components/Modal';
import { useDesk } from '../store';
import { errorMessage } from '../utils';

export function IconHistory({ projectId, onClose }: { projectId: string; onClose: () => void }) {
  const [icons, setIcons] = useState<[string, string][]>([]);
  const toast = useDesk((s) => s.toast);
  const load = useCallback(() => {
    void invoke<[string, string][]>('list_icon_history', { projectId })
      .then(setIcons)
      .catch((e) => toast('error', errorMessage(e)));
  }, [projectId, toast]);
  useEffect(load, [load]);

  const act = async (command: 'use_old_icon' | 'delete_old_icon', name: string) => {
    try {
      await invoke(command, { projectId, name });
      useDesk.setState((s) => ({ iconTick: s.iconTick + 1 }));
      load();
    } catch (e) {
      toast('error', errorMessage(e));
    }
  };

  return (
    <Modal title="Icon đã dùng" subtitle="Bấm vào ảnh để dùng lại. Giữ tối đa 10 ảnh." onClose={onClose} width={480}>
      {!icons.length && <p className="field-hint">Chưa có icon cũ nào.</p>}
      <div className="icon-history">
        {icons.map(([name, url]) => (
          <div key={name}>
            <button type="button" title="Dùng lại icon này" onClick={() => void act('use_old_icon', name)}>
              <img src={url} alt={name} />
            </button>
            <button type="button" className="icon-btn tiny" title="Xóa" onClick={() => void act('delete_old_icon', name)}>
              <Trash2 size={13} color="var(--red)" />
            </button>
          </div>
        ))}
      </div>
    </Modal>
  );
}
