import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import { Copy, FileText, FolderOpen, ScrollText, SquareTerminal, Trash2, X, Hammer, Square } from 'lucide-react';
import { lastBuildFile, runBuild, stopBuild } from '../build';
import { apiTerminalClose, apiTerminalResize, apiTerminalStart, apiTerminalWrite, copyToClipboard } from '../api';
import { useDesk } from '../store';
import { cx, errorMessage, formatTime } from '../utils';

function TerminalView({ projectId, visible }: { projectId: string; visible: boolean }) {
  const hostRef = useRef<HTMLDivElement>(null);
  const visibleRef = useRef(visible);
  visibleRef.current = visible;
  const fitRef = useRef<() => void>(() => undefined);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    let disposed = false;
    let started = false;
    let dataDisposable: { dispose: () => void } | null = null;
    let resizeObserver: ResizeObserver | null = null;
    const timers: number[] = [];

    const term = new Terminal({
      fontFamily: "'JetBrains Mono', 'Cascadia Code', Consolas, monospace",
      fontSize: 12.5,
      lineHeight: 1.25,
      cursorBlink: true,
      cursorStyle: 'bar',
      scrollback: 5000,
      allowProposedApi: true,
      theme: {
        background: '#0b0d12',
        foreground: '#d7dae3',
        cursor: '#f2b48c',
        cursorAccent: '#0b0d12',
        selectionBackground: '#33415599',
        black: '#1e2330',
        red: '#f87171',
        green: '#86efac',
        yellow: '#fcd34d',
        blue: '#93c5fd',
        magenta: '#d8b4fe',
        cyan: '#67e8f9',
        white: '#e5e7eb',
        brightBlack: '#64748b',
        brightRed: '#fca5a5',
        brightGreen: '#bbf7d0',
        brightYellow: '#fde68a',
        brightBlue: '#bfdbfe',
        brightMagenta: '#e9d5ff',
        brightCyan: '#a5f3fc',
        brightWhite: '#f8fafc',
      },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    term.write(
      '\x1b[38;2;148;163;184mĐang mở PowerShell trong thư mục dự án…\x1b[0m\r\n',
    );

    const fitAndResize = () => {
      if (disposed || !visibleRef.current) return;
      if (host.clientWidth < 20 || host.clientHeight < 20) return;
      try {
        fit.fit();
      } catch {
        // bỏ qua lỗi fit tạm thời khi layout chưa xong
      }
      if (started && term.cols > 0 && term.rows > 0) {
        void apiTerminalResize(projectId, term.cols, term.rows).catch(() => undefined);
      }
    };

    const start = async () => {
      try {
        fitAndResize();
        const cols = Math.max(20, term.cols || 100);
        const rows = Math.max(4, term.rows || 24);
        const id = await apiTerminalStart(projectId, cols, rows, (event) => {
          if (disposed) return;
          if (event.type === 'data') {
            try {
              const binary = atob(event.data);
              const bytes = new Uint8Array(binary.length);
              for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
              term.write(bytes);
            } catch {
              // bỏ qua gói dữ liệu hỏng
            }
          } else if (event.type === 'exit') {
            term.write(
              `\r\n\x1b[33m[Tiến trình terminal đã kết thúc${event.message ? `: ${event.message}` : ''}]\x1b[0m\r\n`,
            );
          }
        });
        if (disposed) {
          void apiTerminalClose(id).catch(() => undefined);
          return;
        }
        started = true;
        dataDisposable = term.onData((data) => {
          void apiTerminalWrite(id, data).catch(() => undefined);
        });
        fitAndResize();
      } catch (error) {
        if (disposed) return;
        term.write(`\r\n\x1b[31mKhông mở được terminal: ${errorMessage(error)}\x1b[0m\r\n`);
      }
    };

    fitRef.current = fitAndResize;
    void start();

    resizeObserver = new ResizeObserver(() => {
      window.requestAnimationFrame(fitAndResize);
    });
    resizeObserver.observe(host);
    timers.push(window.setTimeout(fitAndResize, 80));
    timers.push(window.setTimeout(fitAndResize, 320));
    term.onResize(() => {
      if (!started) return;
      if (term.cols > 0 && term.rows > 0) {
        void apiTerminalResize(projectId, term.cols, term.rows).catch(() => undefined);
      }
    });

    return () => {
      disposed = true;
      fitRef.current = () => undefined;
      for (const timer of timers) window.clearTimeout(timer);
      resizeObserver?.disconnect();
      dataDisposable?.dispose();
      term.dispose();
      void apiTerminalClose(projectId).catch(() => undefined);
    };
  }, [projectId]);

  useEffect(() => {
    if (!visible) return;
    const timer = window.setTimeout(() => fitRef.current(), 40);
    return () => window.clearTimeout(timer);
  }, [visible]);

  return <div className={cx('terminal-host', !visible && 'dock-hidden')} ref={hostRef} />;
}

function LogView() {
  const logs = useDesk((s) => s.logs);
  const endRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    endRef.current?.scrollIntoView({ block: 'end' });
  }, [logs.length]);
  if (logs.length === 0) {
    return (
      <div className="log-empty">
        <ScrollText size={22} />
        <p>Chưa có hoạt động nào. Nhật ký ghi lại thao tác dự án, tải xuống, áp dụng, Git và Claude.</p>
      </div>
    );
  }
  return (
    <div className="log-view">
      {logs.map((entry) => (
        <div key={entry.id} className={cx('log-row', entry.kind)}>
          <span className="log-time">{formatTime(entry.at)}</span>
          <span className="log-dot" />
          <span className="log-msg">{entry.message}</span>
        </div>
      ))}
      <div ref={endRef} />
    </div>
  );
}

function BuildLogView() {
  const lines = useDesk((s) => s.buildLogs);
  const endRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    endRef.current?.scrollIntoView({ block: 'end' });
  }, [lines]);
  if (lines.length === 0) {
    return (
      <div className="log-empty">
        <Hammer size={22} />
        <p>Chưa có lần build nào.</p>
      </div>
    );
  }
  return (
    <div className="log-view build-log">
      {lines.join('\n')}
      <div ref={endRef} />
    </div>
  );
}

/** Thời gian build đang chạy, hoặc kết quả và thời gian của lần gần nhất. */
function BuildTime({ projectId }: { projectId: string }) {
  const info = useDesk((s) => s.buildInfo[projectId]);
  const [now, setNow] = useState(Date.now());
  const running = !!info && info.end === undefined;
  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [running]);
  if (!info) return null;
  const seconds = Math.max(0, Math.floor(((info.end ?? now) - info.start) / 1000));
  const time = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
  return (
    <span style={{ color: running ? 'var(--text-3)' : info.ok ? 'var(--green)' : 'var(--red)', fontSize: 12 }}>
      {running ? time : `${info.ok ? '✓' : '✗'} ${time}`}
    </span>
  );
}

export function BottomDock() {
  const projectId = useDesk((s) => s.activeProjectId);
  const bottomTab = useDesk((s) => s.bottomTab);
  const setBottomTab = useDesk((s) => s.setBottomTab);
  const toggleBottom = useDesk((s) => s.toggleBottom);
  const logs = useDesk((s) => s.logs);
  const clearLogs = useDesk((s) => s.clearLogs);
  const hasBuildLog = useDesk((s) => s.buildLogs.length > 0);
  const toast = useDesk((s) => s.toast);

  const copyErrors = () => {
    const text = logs.filter((e) => e.kind === 'error').map((e) => e.message).join('\n\n');
    void copyToClipboard(text).then(() => toast('success', 'Đã copy toàn bộ lỗi.'));
  };
  const copyBuildLog = () => {
    void invoke<string>('copy_build_log', { projectId })
      .then((name) => toast('success', `Đã copy file ${name}, bấm Ctrl+V để dán.`))
      .catch((error) => toast('error', errorMessage(error)));
  };
  const building = useDesk((s) => !!projectId && s.buildRunning.includes(projectId));

  return (
    <footer className="bottom-dock">
      <div className="dock-tabs">
        <button
          type="button"
          className={cx('dock-tab', bottomTab === 'terminal' && 'active')}
          onClick={() => setBottomTab('terminal')}
        >
          <SquareTerminal size={14} /> Terminal
        </button>
        <button
          type="button"
          className={cx('dock-tab', bottomTab === 'log' && 'active')}
          onClick={() => setBottomTab('log')}
        >
          <ScrollText size={14} /> Nhật ký hoạt động
          {logs.length > 0 && <span className="badge">{logs.length}</span>}
        </button>
        <button
          type="button"
          className={cx('dock-tab', bottomTab === 'build' && 'active')}
          onClick={() => setBottomTab('build')}
        >
          <Hammer size={14} /> Nhật ký build
        </button>
        <span className="dock-spacer" />
        {projectId && (
          <button
            type="button"
            className="dock-action"
            onClick={() => void (building ? stopBuild(projectId) : runBuild(projectId))}
            title={building ? 'Dừng build đang chạy' : `Chạy lại: ${lastBuildFile(projectId) ?? 'chưa chọn file'}`}
          >
            {building ? <Square size={13} color="var(--red)" /> : <Hammer size={13} color="var(--accent)" />}
            {building ? 'Dừng' : lastBuildFile(projectId) ? `Build: ${lastBuildFile(projectId)!.split('/').pop()}` : 'Build'}
          </button>
        )}
        {bottomTab === 'log' && logs.some((e) => e.kind === 'error') && (
          <button type="button" className="dock-action" onClick={copyErrors} title="Copy tất cả lỗi báo đỏ">
            <Copy size={13} color="var(--red)" /> Copy lỗi
          </button>
        )}
        {projectId && <BuildTime projectId={projectId} />}
        {bottomTab === 'build' && projectId && (
          <button
            type="button"
            className="dock-action"
            onClick={() => void invoke('open_build_logs', { projectId }).catch((e) => toast('error', errorMessage(e)))}
            title="Mở thư mục build-logs"
          >
            <FolderOpen size={13} color="var(--amber)" /> Thư mục log
          </button>
        )}
        {bottomTab === 'build' && projectId && hasBuildLog && (
          <button type="button" className="dock-action" onClick={copyBuildLog} title="Copy file log đầy đủ của lần build mới nhất">
            <FileText size={13} color="var(--amber)" /> Copy log
          </button>
        )}
        {bottomTab === 'log' && logs.length > 0 && (
          <button type="button" className="dock-action" onClick={clearLogs} title="Xóa toàn bộ nhật ký">
            <Trash2 size={13} /> Xóa
          </button>
        )}
        {bottomTab === 'terminal' && (
          <span className="dock-hint">
            PowerShell
          </span>
        )}
        <button
          type="button"
          className="icon-btn tiny"
          onClick={() => toggleBottom(false)}
          title="Ẩn bảng dưới (Ctrl+`)"
        >
          <X size={14} />
        </button>
      </div>
      <div className="dock-body">
        {projectId ? (
          <TerminalView projectId={projectId} visible={bottomTab === 'terminal'} />
        ) : (
          bottomTab === 'terminal' && (
            <div className="log-empty">
              <SquareTerminal size={22} />
              <p>Chọn một dự án để mở terminal PowerShell tại thư mục gốc.</p>
            </div>
          )
        )}
        {bottomTab === 'log' && <LogView />}
        {bottomTab === 'build' && <BuildLogView />}
      </div>
    </footer>
  );
}
