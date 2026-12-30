import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { FolderCode } from 'lucide-react';
import { useDesk } from '../store';
import { hueFromString } from '../utils';

/** Icon do người dùng đặt; chưa đặt thì là thư mục code trên nền màu riêng của dự án. */
export function ProjectIcon({ id, name, size }: { id: string; name: string; size: number }) {
  const tick = useDesk((s) => s.iconTick);
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    void invoke<string | null>('get_project_icon', { projectId: id })
      .catch(() => null)
      .then((next) => alive && setUrl(next));
    return () => {
      alive = false;
    };
  }, [id, tick]);
  const hue = hueFromString(id + name);
  const box = { width: size, height: size, borderRadius: size / 4, flex: 'none' };
  if (url) return <img src={url} alt="" style={{ ...box, objectFit: 'cover' }} />;
  return (
    <span
      style={{
        ...box,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        color: `hsl(${hue} 75% 70%)`,
        background: `hsl(${hue} 40% 18%)`,
      }}
    >
      <FolderCode size={Math.round(size * 0.55)} />
    </span>
  );
}

export async function setProjectIcon(projectId: string, image: string) {
  await invoke('set_project_icon', { projectId, image });
  useDesk.setState((s) => ({ iconTick: s.iconTick + 1 }));
}
