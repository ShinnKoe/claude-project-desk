import { useEffect, useRef, useState, type FormEvent } from 'react';
import { CaseSensitive, Search as SearchIcon, TextSearch } from 'lucide-react';
import { apiSearchProject } from '../api';
import { useDesk } from '../store';
import type { SearchMatch } from '../types';
import { cx, errorMessage } from '../utils';
import { Spinner } from './Modal';

export function SearchPanel() {
  const projectId = useDesk((s) => s.activeProjectId);
  const requestReveal = useDesk((s) => s.requestReveal);
  const toast = useDesk((s) => s.toast);
  const [query, setQuery] = useState('');
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [results, setResults] = useState<SearchMatch[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [elapsed, setElapsed] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const seqRef = useRef(0);

  useEffect(() => {
    inputRef.current?.focus();
  }, [projectId]);

  useEffect(() => {
    setResults(null);
    setError(null);
    setQuery('');
  }, [projectId]);

  if (!projectId) return null;

  const runSearch = async (event?: FormEvent) => {
    event?.preventDefault();
    const q = query.trim();
    if (!q) {
      setResults(null);
      setError(null);
      return;
    }
    const seq = ++seqRef.current;
    setLoading(true);
    setError(null);
    const started = performance.now();
    try {
      const found = await apiSearchProject(projectId, q, caseSensitive);
      if (seq !== seqRef.current) return;
      setResults(found);
      setElapsed(Math.max(1, Math.round(performance.now() - started)));
    } catch (err) {
      if (seq !== seqRef.current) return;
      const message = errorMessage(err);
      setError(message);
      toast('error', message);
    } finally {
      if (seq === seqRef.current) setLoading(false);
    }
  };

  const grouped = new Map<string, SearchMatch[]>();
  for (const match of results ?? []) {
    const list = grouped.get(match.path) ?? [];
    list.push(match);
    grouped.set(match.path, list);
  }

  return (
    <div className="search-panel">
      <form className="search-form" onSubmit={(e) => void runSearch(e)}>
        <div className="search-input">
          <SearchIcon size={14} />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Tìm trong toàn bộ source…"
            spellCheck={false}
            aria-label="Nội dung cần tìm"
          />
          {loading && <Spinner size={13} />}
        </div>
        <div className="search-options">
          <button
            type="button"
            className={cx('chip-toggle', caseSensitive && 'active')}
            onClick={() => setCaseSensitive((v) => !v)}
            title="Phân biệt chữ hoa / chữ thường"
          >
            <CaseSensitive size={14} /> Aa
          </button>
          <button type="submit" className="btn primary small" disabled={loading || !query.trim()}>
            <TextSearch size={13} /> Tìm
          </button>
        </div>
      </form>
      <div className="search-hint">
        Bỏ qua <code>node_modules</code>, <code>.git</code>, <code>dist</code>, <code>target</code> và file nhị phân.
      </div>
      <div className="search-results">
        {error && <div className="inline-error">{error}</div>}
        {results === null && !error && (
          <div className="side-empty">
            <TextSearch size={22} />
            <p>Nhập từ khóa rồi nhấn Enter.</p>
            <small>Kết quả sẽ mở đúng dòng trong trình soạn thảo.</small>
          </div>
        )}
        {results !== null && results.length === 0 && (
          <div className="side-empty">
            <p>Không tìm thấy “{query.trim()}”.</p>
            <small>Thử bỏ phân biệt hoa/thường hoặc từ khóa ngắn hơn.</small>
          </div>
        )}
        {results !== null && results.length > 0 && (
          <>
            <div className="search-summary">
              {results.length} kết quả trong {grouped.size} file · {elapsed} ms
              {results.length >= 300 ? ' (hiển thị tối đa 300)' : ''}
            </div>
            {[...grouped.entries()].map(([path, matches]) => (
              <div key={path} className="search-group">
                <div className="search-file" title={path}>
                  {path}
                </div>
                {matches.map((match, index) => (
                  <button
                    key={`${match.line}:${match.column}:${index}`}
                    type="button"
                    className="search-hit"
                    onClick={() => void requestReveal(projectId, path, match.line, match.column)}
                    title="Mở file tại dòng này"
                  >
                    <span className="hit-line">{match.line}</span>
                    <span className="hit-preview">{match.preview.trim() || '(dòng trống)'}</span>
                  </button>
                ))}
              </div>
            ))}
          </>
        )}
      </div>
    </div>
  );
}
