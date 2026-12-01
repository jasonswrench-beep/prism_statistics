// The procedure search in the toolbar (FAM-02, SCR05): type a familiar name or alias, choose with the arrow keys and
// Enter, and the same dialog opens as from the menu. A combobox with a list of matches, each naming where it is in the
// menus so the search also teaches the map.

import { useEffect, useId, useMemo, useRef, useState } from 'react';
import type { Menu } from './MenuBar';
import { collect, search } from '../procedures';

export function ProcedureSearch({ menus, focusSignal }: { menus: Menu[]; focusSignal: number }) {
  const [query, setQuery] = useState('');
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useId();
  const procedures = useMemo(() => collect(menus), [menus]);
  const found = useMemo(() => search(procedures, query), [procedures, query]);

  useEffect(() => {
    if (focusSignal) {
      input.current?.focus();
      input.current?.select();
    }
  }, [focusSignal]);
  useEffect(() => setAt(0), [query]);

  const choose = (i: number) => {
    const p = found[i];
    if (!p || p.disabled) return;
    setOpen(false);
    setQuery('');
    input.current?.blur();
    p.onSelect();
  };

  const onKey = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      setOpen(true);
      if (found.length) setAt((a) => (a + (e.key === 'ArrowDown' ? 1 : found.length - 1)) % found.length);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      choose(at);
    } else if (e.key === 'Escape') {
      if (open && query) {
        e.stopPropagation();
        setOpen(false);
      } else {
        setQuery('');
        input.current?.blur();
      }
    }
  };

  const shown = open && query.trim() !== '';
  return (
    <div className="procsearch">
      <input
        ref={input}
        type="search"
        role="combobox"
        aria-label="Find a procedure"
        aria-expanded={shown}
        aria-controls={list}
        aria-autocomplete="list"
        aria-activedescendant={shown && found[at] ? `${list}-${at}` : undefined}
        placeholder="Find a procedure (Ctrl+K)"
        value={query}
        onChange={(e) => (setQuery(e.target.value), setOpen(true))}
        onFocus={() => setOpen(true)}
        onBlur={() => window.setTimeout(() => setOpen(false), 150)}
        onKeyDown={onKey}
      />
      {shown && (
        <ul id={list} role="listbox" aria-label="Procedures found" className="procsearch-list">
          {found.length === 0 && (
            <li className="muted" role="option" aria-selected={false} aria-disabled="true">
              No procedure by that name. Try another word, or Help me choose.
            </li>
          )}
          {found.map((p, i) => (
            <li
              key={`${p.path.join('/')}/${p.label}`}
              id={`${list}-${i}`}
              role="option"
              aria-selected={i === at}
              aria-disabled={p.disabled || undefined}
              onMouseDown={(e) => (e.preventDefault(), choose(i))}
              onMouseEnter={() => setAt(i)}
            >
              <span>{p.label}</span>
              <small>
                {p.path.join(' › ')}
                {p.disabled ? ' · open data first' : ''}
              </small>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
