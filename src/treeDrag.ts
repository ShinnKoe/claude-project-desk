/** Kéo thả trong cây file bằng chuột (Tauri chặn kéo thả HTML5 trên Windows), có nhãn bay theo con trỏ. */
export function startTreeDrag(
  down: { clientX: number; clientY: number },
  source: string,
  onDrop: (folder: string) => void,
) {
  const name = source.split('/').pop()!;
  let ghost: HTMLDivElement | null = null;
  let hover: Element | null = null;
  let folder: string | null = null;

  const move = (e: MouseEvent) => {
    if (!ghost) {
      if (Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < 8) return;
      ghost = document.body.appendChild(document.createElement('div'));
      ghost.className = 'drag-ghost';
      document.body.style.cursor = 'grabbing';
    }
    const element = e.target as HTMLElement;
    const row = element.closest<HTMLElement>('[data-path]');
    hover?.classList.remove('drop-target');
    hover = null;
    folder = null;
    if (element.closest('.tree-scroll')) {
      // Lên thư mục = vào thư mục đó; lên file = cùng thư mục; chỗ trống = gốc.
      const path = row?.dataset.path ?? '';
      folder = row?.dataset.dir ? path : path.split('/').slice(0, -1).join('/');
      hover = row?.dataset.dir ? row : element.closest('.tree-scroll');
      hover?.classList.add('drop-target');
    }
    ghost.textContent = folder === null ? `⊘ ${name}` : `${name}  →  ${folder || 'thư mục gốc'}`;
    ghost.style.left = `${e.clientX + 14}px`;
    ghost.style.top = `${e.clientY + 10}px`;
  };

  const end = () => {
    window.removeEventListener('mousemove', move);
    window.removeEventListener('mouseup', end);
    window.removeEventListener('blur', cancel);
    hover?.classList.remove('drop-target');
    document.body.style.cursor = '';
    if (ghost && folder !== null) onDrop(folder);
    ghost?.remove();
  };
  const cancel = () => {
    folder = null;
    end();
  };

  window.addEventListener('mousemove', move);
  window.addEventListener('mouseup', end);
  window.addEventListener('blur', cancel);
}
