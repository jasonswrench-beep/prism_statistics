// The classic menu bar (FAM-01): File, Edit, View, Data, Transform, Analyze, Graphs, Results, Tools, Help.
// Menus open on click or Enter, move with the arrow keys, and close with Escape. Items that aren't built yet are shown
// as "Coming in a later release" so the map stays familiar while the app grows.

import { useEffect, useLayoutEffect, useRef, useState } from 'react';

export interface MenuItem {
  label: string;
  /** The dialog the item opens, so a procedure search finds its aliases (procedures.ts). */
  id?: string;
  /** Left out of the procedure search (Undo, Save and the like). */
  noSearch?: boolean;
  shortcut?: string;
  onSelect?: () => void;
  disabled?: boolean;
  later?: boolean;
  submenu?: (MenuItem | '-')[];
}

export type MenuEntry = MenuItem | '-';

export interface Menu {
  label: string;
  items: MenuEntry[];
}

export function MenuBar({ menus }: { menus: Menu[] }) {
  const [open, setOpen] = useState<number | null>(null);
  const [sub, setSub] = useState<string | null>(null);
  const barRef = useRef<HTMLElement>(null);

  // Keep an open menu inside the window (PS-21): a menu taller than the room below it scrolls, and a submenu is placed
  // where it fits, beside its item, moved up or to the left as needed. A fixed position keeps the scrolling menu from
  // cutting it off. The narrow layout (submenus inline) is left to the style sheet.
  useLayoutEffect(() => {
    const bar = barRef.current;
    if (!bar || open === null) return;
    if (window.innerWidth <= 700) {
      bar.querySelectorAll<HTMLElement>('.menu').forEach((m) => m.removeAttribute('style'));
      return;
    }
    const top = bar.querySelector<HTMLElement>(':scope > .mb > .menu.open');
    if (top) {
      top.style.maxHeight = `${Math.max(160, window.innerHeight - top.getBoundingClientRect().top - 8)}px`;
      top.style.overflowY = 'auto';
    }
    const menu = bar.querySelector<HTMLElement>('.sub > .menu.open');
    const item = menu?.previousElementSibling as HTMLElement | null;
    if (!menu || !item) return;
    const r = item.getBoundingClientRect();
    menu.style.position = 'fixed';
    menu.style.maxHeight = `${window.innerHeight - 16}px`;
    menu.style.overflowY = 'auto';
    const w = menu.offsetWidth;
    const h = menu.offsetHeight;
    menu.style.left = `${r.right + w + 8 > window.innerWidth ? Math.max(8, r.left - w) : r.right}px`;
    menu.style.top = `${Math.max(8, Math.min(r.top - 7, window.innerHeight - 8 - h))}px`;
  }, [open, sub]);

  useEffect(() => {
    const close = (e: MouseEvent) => {
      if (!barRef.current?.contains(e.target as Node)) setOpen(null);
    };
    document.addEventListener('mousedown', close);
    return () => document.removeEventListener('mousedown', close);
  }, []);

  useEffect(() => {
    if (open === null) return;
    const first = barRef.current?.querySelector<HTMLElement>(`[data-menu="${open}"] [role=menuitem]:not([aria-disabled=true])`);
    first?.focus();
  }, [open]);

  const choose = (item: MenuItem) => {
    if (item.disabled || item.later || !item.onSelect) return;
    setOpen(null);
    setSub(null);
    item.onSelect();
  };

  const onMenuKey = (e: React.KeyboardEvent<HTMLDivElement>, index: number) => {
    const items = Array.from(e.currentTarget.querySelectorAll<HTMLElement>(':scope > [role=menuitem], :scope > .sub > [role=menuitem]'));
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next = (at + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length;
      items[next]?.focus();
    } else if (e.key === 'Escape') {
      setOpen(null);
      barRef.current?.querySelector<HTMLElement>(`[data-top="${index}"]`)?.focus();
    } else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      const next = (index + (e.key === 'ArrowRight' ? 1 : menus.length - 1)) % menus.length;
      setOpen(next);
    }
  };

  const renderItems = (entries: MenuEntry[], path: string) =>
    entries.map((entry, i) => {
      if (entry === '-') return <hr key={`${path}-${i}`} />;
      const key = `${path}-${entry.label}`;
      if (entry.submenu) {
        return (
          <div className="sub" key={key} onMouseEnter={() => setSub(key)} onMouseLeave={() => setSub(null)}>
            <button type="button" role="menuitem" aria-haspopup="menu" aria-expanded={sub === key} onClick={() => setSub(sub === key ? null : key)} onKeyDown={(e) => e.key === 'ArrowRight' && (e.stopPropagation(), setSub(key))}>
              {entry.label}
              <span className="kbd">›</span>
            </button>
            <div className={`menu ${sub === key ? 'open' : ''}`} role="menu" aria-label={entry.label} onKeyDown={(e) => e.key === 'ArrowLeft' && (e.stopPropagation(), setSub(null))}>
              {renderItems(entry.submenu, key)}
            </div>
          </div>
        );
      }
      const inactive = entry.disabled || entry.later || !entry.onSelect;
      return (
        <button type="button" role="menuitem" key={key} aria-disabled={inactive || undefined} onClick={() => choose(entry)}>
          {entry.label}
          {entry.later ? <span className="later">Later release</span> : entry.shortcut ? <span className="kbd">{entry.shortcut}</span> : null}
        </button>
      );
    });

  return (
    <nav className="menubar" role="menubar" aria-label="Main menu" ref={barRef}>
      {menus.map((m, i) => (
        <div className="mb" key={m.label}>
          <button type="button" data-top={i} aria-haspopup="menu" aria-expanded={open === i} onClick={() => setOpen(open === i ? null : i)} onMouseEnter={() => open !== null && setOpen(i)}>
            {m.label}
          </button>
          <div className={`menu ${open === i ? 'open' : ''}`} role="menu" aria-label={m.label} data-menu={i} onKeyDown={(e) => onMenuKey(e, i)}>
            {renderItems(m.items, m.label)}
          </div>
        </div>
      ))}
    </nav>
  );
}
