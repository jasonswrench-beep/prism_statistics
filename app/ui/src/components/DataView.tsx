// Data View: the cases as a grid. Empty cells and user-missing codes look different from values, so they're never
// mistaken for data. Value labels can be shown in place of codes. The grid is browse-only until that switch is turned
// off; then a double-click (or Enter) edits a cell, and every edit is recorded like any other change.
//
// Only the cells in view (and a margin) are drawn, so wide and long data scroll as quickly as small data
// (gridwindow.ts); empty spacer cells keep the scroll bars the size of the whole grid.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent as KeyEvent } from 'react';
import { call } from '../bridge';
import { columnWidth, offsets, visibleColumns, visibleRows } from '../gridwindow';
import type { CellValue, DatasetInfo, RowsPage, VariableInfo } from '../types';
import { Modal } from './Modal';
import { CaseForm } from './CaseForm';
import { getSettings } from '../settings';

type Change = { row: number; name: string; old: string | null; new: string | null; problem: string | null };
type PastePlan = { changes: Change[]; new_cases: number; left_out: number; problems: number };

const PAGE = 500;

/** Edit › Find (Ctrl+F) or Go to Case or Variable (Ctrl+G); n changes on every request so the same one can repeat. */
export type FindRequest = { mode: 'find' | 'goto' | 'replace'; n: number };
type ReplacePlan = { changes: { row: number; name: string; old: string; new: string }[]; total: number; problems: { row: number; name: string; old: string; why: string }[] };

/** The leading variables to freeze: those whose role is ID, or else a first variable that looks like an identifier. */
export function leadingIds(vars: VariableInfo[]): number {
  let n = 0;
  while (n < vars.length && vars[n].role === 'id') n += 1;
  if (n) return n;
  const v = vars[0];
  return v && v.measure === 'nominal' && (/^(id|case_?id|.+_id)$/i.test(v.name) || /[a-z]ID$/.test(v.name)) ? 1 : 0;
}
type Found = { matches: { row: number; name: string }[]; total: number };

export function DataView({ dataset, onEdited, onGrew, onCopied, request, entering }: { dataset: DatasetInfo; onEdited?: () => void; onGrew?: (message: string) => void; onCopied?: (message: string) => void; request?: FindRequest | null; entering?: boolean }) {
  const [rows, setRows] = useState<CellValue[][]>([]);
  // The rows Select Cases leaves out, greyed so the filter shows in the data (PS-12).
  const [out, setOut] = useState<Set<number>>(() => new Set());
  useEffect(() => {
    let live = true;
    call<{ excluded?: number[] }>('selected_cases', { rows: true }).then(
      (r) => live && setOut(new Set(r.excluded ?? [])),
      () => live && setOut(new Set()),
    );
    return () => {
      live = false;
    };
  }, [dataset]);
  const [labels, setLabels] = useState(() => getSettings().valueLabels);
  // A new dataset opens ready for typing (manual entry); other data open as the setting says.
  const [browseOnly, setBrowseOnly] = useState(() => !entering && getSettings().browseOnly);
  const [adding, setAdding] = useState(false);
  // Delete cases (PS-10): the selected rows, after a second click on the same button.
  const [confirmCases, setConfirmCases] = useState(false);
  // One case at a time, as a form a screen reader reads in order (ACC-03).
  const [oneCase, setOneCase] = useState(() => getSettings().oneCase);
  // A range of cells (SCR03): from where the mouse went down (or Shift+arrows began) to where it is now.
  const [sel, setSel] = useState<{ r0: number; c0: number; r1: number; c1: number } | null>(null);
  const dragging = useRef(false);
  useEffect(() => {
    const up = () => (dragging.current = false);
    window.addEventListener('mouseup', up);
    return () => window.removeEventListener('mouseup', up);
  }, []);
  // Columns frozen at the left: identifiers by default (a leading variable whose role is ID, or that looks like one).
  const [frozen, setFrozen] = useState(() => leadingIds(dataset.variables));
  // Replace, beside Find (Edit › Replace, Ctrl+H).
  const [replacing, setReplacing] = useState(false);
  const [withText, setWithText] = useState('');
  const [replacePlan, setReplacePlan] = useState<ReplacePlan | null>(null);
  const [editing, setEditing] = useState<{ row: number; col: number; text: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [focus, setFocus] = useState<{ row: number; col: number } | null>(null);
  const [pending, setPending] = useState<{ row: number; name: string; text: string; plan: PastePlan } | null>(null);
  const [applying, setApplying] = useState(false);
  // The find bar.
  const [bar, setBar] = useState<'find' | 'goto' | null>(null);
  const [query, setQuery] = useState('');
  const [within, setWithin] = useState('');
  const [whole, setWhole] = useState(false);
  const [found, setFound] = useState<Found | null>(null);
  const [at, setAt] = useState(0);
  const [caseNo, setCaseNo] = useState('');
  const [gotoVar, setGotoVar] = useState('');
  const [target, setTarget] = useState<{ row: number; col: number } | null>(null);
  const findRef = useRef<HTMLInputElement>(null);
  const gotoRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  // The part of the grid in view, and the sizes the window sums need (measured once drawn).
  const [view, setView] = useState({ top: 0, left: 0, width: 1200, height: 800 });
  const [measured, setSizes] = useState({ row: 31, head: 48 });
  // The case-number column fits the largest case number.
  const sizes = { ...measured, rn: Math.max(52, String(dataset.rows).length * 8 + 24) };
  const focusNext = useRef<{ row: number; col: number } | null>(null);
  /** The case being typed in through the + row: Enter keeps moving right in it, as it did in the + row. */
  const typingCase = useRef<number | null>(null);
  // Column widths from each variable's name and label and the first page of cases, fixed so the window can be summed.
  const sampled = rows.length > 0;
  const widths = useMemo(() => dataset.variables.map((v, j) => columnWidth(v, rows.map((r) => r[j]))), [dataset, sampled]); // eslint-disable-line react-hooks/exhaustive-deps
  const edges = useMemo(() => offsets(widths), [widths]);
  const [c0, c1] = visibleColumns(edges, view.left, Math.max(0, view.width - sizes.rn));
  // The columns drawn, left to right: the frozen ones, then those in view; a negative number is a spacer that wide.
  const fz = Math.min(frozen, dataset.variables.length);
  const drawn: number[] = (() => {
    const from = Math.max(c0, fz);
    const to = Math.max(c1, fz);
    const out: number[] = [];
    for (let j = 0; j < fz; j++) out.push(j);
    if (from > fz) out.push(-(edges[from] - edges[fz]));
    for (let j = from; j < to; j++) out.push(j);
    if (to < widths.length) out.push(-(edges[widths.length] - edges[to]));
    return out;
  })();
  const inSel = (i: number, j: number) => !!sel && i >= Math.min(sel.r0, sel.r1) && i <= Math.max(sel.r0, sel.r1) && j >= Math.min(sel.c0, sel.c1) && j <= Math.max(sel.c0, sel.c1);
  const [r0, r1] = visibleRows(rows.length, sizes.row, view.top, Math.max(0, view.height - sizes.head));
  /** Scrolls so the cell is drawn and in view (centred when it was out of view). */
  const reveal = (row: number, col: number) => {
    const sc = scrollRef.current;
    if (!sc) return;
    const y = sizes.head + row * sizes.row;
    if (y < sc.scrollTop + sizes.head || y + sizes.row > sc.scrollTop + sc.clientHeight) sc.scrollTop = Math.max(0, y - sc.clientHeight / 2);
    const x = sizes.rn + (edges[col] ?? 0);
    const w = widths[col] ?? 0;
    if (x < sc.scrollLeft + sizes.rn || x + w > sc.scrollLeft + sc.clientWidth) sc.scrollLeft = Math.max(0, x - sc.clientWidth / 2);
    setView((v) => ({ ...v, top: sc.scrollTop, left: sc.scrollLeft }));
  };
  // Editing: one cell at a time is a tab stop (the last one used, else the first), and the arrow keys move between cells.
  // One stop and shared handlers instead of one per cell keep large data quick when Browse only is turned off.
  const stop = focus ?? { row: 0, col: 0 };
  // The tab stop is drawn only while it's in view; otherwise the first cell in view is the stop.
  const stopAt = (() => {
    const [a, b] = visibleColumns(edges, view.left, Math.max(0, view.width - sizes.rn));
    const [p, q] = visibleRows(rows.length, sizes.row, view.top, Math.max(0, view.height - sizes.head));
    return stop.row >= p && stop.row < q && stop.col >= a && stop.col < b ? stop : { row: p, col: a };
  })();
  const cellAt = (e: { target: EventTarget }) => {
    const m = (e.target as HTMLElement).closest?.('td[data-cell]')?.getAttribute('data-cell')?.split('-');
    return m ? { row: Number(m[0]), col: Number(m[1]) } : null;
  };
  // While editing, with every case loaded, a blank row after the last case takes a new one.
  const entryRow = !browseOnly && dataset.variables.length > 0 && rows.length === dataset.rows;
  const moveTo = (row: number, col: number) => {
    if (row < 0 || col < 0 || row >= rows.length + (entryRow ? 1 : 0) || col >= dataset.variables.length) return;
    setFocus({ row, col });
    const el = scrollRef.current?.querySelector<HTMLElement>(`[data-cell="${row}-${col}"]`);
    if (el) el.focus();
    else focusNext.current = { row, col };
    reveal(row, col);
  };
  // A cell moved to while it wasn't drawn gets the focus once it is.
  useEffect(() => {
    const f = focusNext.current;
    if (!f) return;
    const el = scrollRef.current?.querySelector<HTMLElement>(`[data-cell="${f.row}-${f.col}"]`);
    if (el) {
      focusNext.current = null;
      el.focus();
    }
  });
  // The view's size, and the row, header and row-number sizes as drawn.
  useLayoutEffect(() => {
    const sc = scrollRef.current;
    if (!sc) return;
    const measure = () => {
      setView((v) => (v.width === sc.clientWidth && v.height === sc.clientHeight ? v : { ...v, width: sc.clientWidth, height: sc.clientHeight }));
      const head = sc.querySelector<HTMLElement>('thead tr')?.offsetHeight;
      const row = sc.querySelector<HTMLElement>('tbody tr.r')?.offsetHeight;
      setSizes((s) => (head && row && (s.head !== head || s.row !== row) ? { head, row } : s));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(sc);
    return () => ro.disconnect();
  }, [rows.length > 0, dataset]); // eslint-disable-line react-hooks/exhaustive-deps
  const onGridKey = (e: KeyEvent) => {
    const c = cellAt(e);
    if (browseOnly || editing || !c) return;
    const step: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
    if (step[e.key] && e.shiftKey) {
      e.preventDefault();
      const r = Math.max(0, Math.min(rows.length - 1, (sel?.r1 ?? c.row) + step[e.key][0]));
      const k = Math.max(0, Math.min(dataset.variables.length - 1, (sel?.c1 ?? c.col) + step[e.key][1]));
      setSel((s) => ({ r0: s?.r0 ?? c.row, c0: s?.c0 ?? c.col, r1: r, c1: k }));
      return;
    }
    if ((e.key === 'Delete' || e.key === 'Backspace') && c.row < rows.length) {
      e.preventDefault();
      clearRange(sel ?? { r0: c.row, c0: c.col, r1: c.row, c1: c.col });
      return;
    }
    if (e.key === 'Escape' && sel) {
      setSel(null);
      return;
    }
    if (e.key === 'Enter' || e.key === 'F2') {
      e.preventDefault();
      startEdit(c.row, c.col);
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      // Typing on a cell starts editing it with what was typed, as in a spreadsheet.
      e.preventDefault();
      setError(null);
      setEditing({ row: c.row, col: c.col, text: e.key });
    } else if (step[e.key]) {
      e.preventDefault();
      setSel(null);
      moveTo(c.row + step[e.key][0], c.col + step[e.key][1]);
    }
  };

  useEffect(() => {
    if (!request) return;
    setBar(request.mode === 'goto' ? 'goto' : 'find');
    if (request.mode === 'replace') setReplacing(true);
    window.setTimeout(() => (request.mode === 'goto' ? gotoRef : findRef).current?.focus(), 0);
  }, [request]);
  useEffect(() => {
    setFound(null);
    setTarget(null);
  }, [dataset]);
  // Bring the cell being shown into view.
  useEffect(() => {
    if (target && target.row < rows.length) reveal(target.row, target.col);
  }, [target, rows.length]); // eslint-disable-line react-hooks/exhaustive-deps

  /** Loads the cases up to `row` (Data View shows them a page at a time), then shows that cell. */
  const showCell = async (row: number, col: number) => {
    try {
      let have = rows.length;
      const extra: CellValue[][] = [];
      while (have <= row) {
        const p = await call<RowsPage>('rows', { start: have, count: Math.min(2000, row - have + PAGE) });
        if (!p.rows.length) break;
        extra.push(...p.rows);
        have += p.rows.length;
      }
      if (extra.length) setRows((r) => [...r, ...extra]);
      setTarget({ row, col });
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const colOf = (name: string) => dataset.variables.findIndex((v) => v.name === name);
  const runFind = async () => {
    setError(null);
    try {
      const f = await call<Found>('find', { text: query, variable: within || null, whole, labels });
      setFound(f);
      setAt(0);
      if (f.matches.length) await showCell(f.matches[0].row, colOf(f.matches[0].name));
      else setTarget(null);
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const step = async (d: number) => {
    if (!found?.matches.length) return;
    const k = (at + d + found.matches.length) % found.matches.length;
    setAt(k);
    await showCell(found.matches[k].row, colOf(found.matches[k].name));
  };
  const goTo = async () => {
    setError(null);
    const n = caseNo.trim() ? Number(caseNo) : null;
    if (n !== null && (!Number.isInteger(n) || n < 1 || n > dataset.rows)) return setError(`Type a case number from 1 to ${dataset.rows}.`);
    const col = gotoVar ? colOf(gotoVar) : target?.col ?? 0;
    await showCell(n !== null ? n - 1 : target?.row ?? 0, col);
  };
  const closeBar = () => {
    setBar(null);
    setTarget(null);
    setReplacing(false);
  };

  useEffect(() => {
    let live = true;
    call<RowsPage>('rows', { start: 0, count: PAGE })
      .then((p) => live && setRows(p.rows))
      .catch((e: Error) => live && setError(e.message));
    return () => {
      live = false;
    };
  }, [dataset]);

  const more = async () => {
    try {
      const p = await call<RowsPage>('rows', { start: rows.length, count: PAGE });
      setRows((r) => [...r, ...p.rows]);
    } catch (e) {
      setError((e as Error).message);
    }
  };

  const raw = (c: CellValue | undefined) => (c === null || c === undefined ? '' : typeof c === 'object' ? (c.text ?? String(c.missing)) : String(c));
  const startEdit = (row: number, col: number) => {
    if (browseOnly) return;
    setError(null);
    setEditing({ row, col, text: raw(rows[row]?.[col]) });
  };
  const commit = async () => {
    if (!editing) return;
    const { row, col, text } = editing;
    setEditing(null);
    if (text === raw(rows[row]?.[col])) return;
    try {
      const p = await call<RowsPage>('set_cell', { row, name: dataset.variables[col].name, value: text });
      if (row >= rows.length) {
        // A new case: the grid reloads with it, and the focus stays in its row for the next value.
        focusNext.current = col + 1 < dataset.variables.length ? { row, col: col + 1 } : { row: row + 1, col: 0 };
        typingCase.current = col + 1 < dataset.variables.length ? row : null;
        setRows((r) => [...r, p.rows[0]]);
        onGrew?.(`Case ${row + 1} added.`);
      } else if (typingCase.current === row) {
        // Still typing the new case: on to the next variable, and after the last one to the + row for another case.
        const last = col + 1 >= dataset.variables.length;
        focusNext.current = last ? { row: row + 1, col: 0 } : { row, col: col + 1 };
        if (last) typingCase.current = null;
        setRows((r) => r.map((x, i) => (i === row ? p.rows[0] : x)));
        onEdited?.();
      } else {
        // The focus moves down a row, as in a spreadsheet.
        typingCase.current = null;
        focusNext.current = { row: Math.min(row + 1, rows.length - (entryRow ? 0 : 1)), col };
        setRows((r) => r.map((x, i) => (i === row ? p.rows[0] : x)));
        onEdited?.();
      }
    } catch (e) {
      setError((e as Error).message);
    }
  };
  /** Ctrl+C: the range as tab-separated text, as shown (codes or labels), loading any cases not loaded yet. */
  const copyRange = async (e: React.ClipboardEvent) => {
    if (!sel || editing) return;
    e.preventDefault();
    const [a, b] = [Math.min(sel.r0, sel.r1), Math.max(sel.r0, sel.r1)];
    const [p, q] = [Math.min(sel.c0, sel.c1), Math.max(sel.c0, sel.c1)];
    try {
      let have = rows;
      if (b >= rows.length) {
        const page = await call<RowsPage>('rows', { start: rows.length, count: b - rows.length + 1 });
        have = [...rows, ...page.rows];
      }
      const lines: string[] = [];
      for (let i = a; i <= b && i < have.length; i++) {
        const cells: string[] = [];
        for (let j = p; j <= q; j++) cells.push(show(dataset.variables[j], have[i][j]).text);
        lines.push(cells.join('\t'));
      }
      await navigator.clipboard.writeText(lines.join('\n'));
      const n = (b - a + 1) * (q - p + 1);
      onCopied?.(`Copied ${n.toLocaleString()} cell${n === 1 ? '' : 's'}.`);
    } catch (err) {
      setError(`The cells could not be copied: ${(err as Error).message}`);
    }
  };
  /** Delete: the range made empty (missing), shown in the paste preview first, like any paste. */
  const clearRange = async (r: { r0: number; c0: number; r1: number; c1: number }) => {
    if (browseOnly) return;
    const [a, b] = [Math.min(r.r0, r.r1), Math.min(Math.max(r.r0, r.r1), dataset.rows - 1)];
    const [p, q] = [Math.min(r.c0, r.c1), Math.max(r.c0, r.c1)];
    const text = Array.from({ length: b - a + 1 }, () => Array.from({ length: q - p + 1 }, () => '').join('\t')).join('\n') + '\n';
    const name = dataset.variables[p].name;
    try {
      const res = await call<{ plan: PastePlan }>('paste_cells', { row: a, name, text });
      if (!res.plan.changes.length) return;
      setPending({ row: a, name, text, plan: res.plan });
    } catch (err) {
      setError((err as Error).message);
    }
  };
  const previewReplace = async () => {
    if (browseOnly) return;
    setError(null);
    try {
      setReplacePlan(await call<ReplacePlan>('replace_values', { text: query, with: withText, variable: within || null, whole }));
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const replaceOne = async () => {
    if (browseOnly) return;
    const m = found?.matches[at];
    if (!m) return runFind();
    setError(null);
    try {
      await call('replace_values', { text: query, with: withText, whole, only: [m.row, m.name], apply: true });
      onEdited?.();
      const p = await call<RowsPage>('rows', { start: m.row, count: 1 });
      setRows((r) => r.map((x, i) => (i === m.row ? p.rows[0] : x)));
      // On to the next match, found afresh since this one may no longer match.
      const f = await call<Found>('find', { text: query, variable: within || null, whole, labels: false });
      setFound(f);
      const next = f.matches.findIndex((x) => x.row > m.row || (x.row === m.row && colOf(x.name) > colOf(m.name)));
      const k = next < 0 ? 0 : next;
      setAt(k);
      if (f.matches.length) await showCell(f.matches[k].row, colOf(f.matches[k].name));
      else setTarget(null);
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const replaceAll = async () => {
    setError(null);
    try {
      const r = await call<{ replaced: number }>('replace_values', { text: query, with: withText, variable: within || null, whole, apply: true });
      setReplacePlan(null);
      setFound(null);
      setTarget(null);
      onGrew?.(`Replaced ${r.replaced.toLocaleString()} cell${r.replaced === 1 ? '' : 's'}.`);
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const addVariable = async (name: string, text: boolean, label: string) => {
    await call<DatasetInfo>('add_variable', { name, text, label: label || null });
    setAdding(false);
    onGrew?.(`Added ${name}. Type its values in Data View, or set its details in Variable View.`);
  };

  // Paste (browse-only off): a preview of every cell it changes, then Apply.
  const onPaste = async (e: React.ClipboardEvent) => {
    if (browseOnly || editing || !focus) return;
    const text = e.clipboardData.getData('text/plain');
    if (!text) return;
    e.preventDefault();
    setError(null);
    const name = dataset.variables[focus.col].name;
    try {
      const r = await call<{ plan: PastePlan }>('paste_cells', { row: focus.row, name, text });
      setPending({ row: focus.row, name, text, plan: r.plan });
    } catch (err) {
      setError((err as Error).message);
    }
  };
  const deleteCases = async () => {
    if (browseOnly || !sel) return;
    const lo = Math.min(sel.r0, sel.r1);
    const hi = Math.min(Math.max(sel.r0, sel.r1), rows.length - 1);
    if (hi < lo) return;
    if (!confirmCases) return setConfirmCases(true);
    setConfirmCases(false);
    try {
      setError(null);
      const r = await call<{ report: { deleted: number } }>('delete_cases', { rows: Array.from({ length: hi - lo + 1 }, (_, k) => lo + k) });
      setSel(null);
      onGrew?.(`${r.report.deleted} case${r.report.deleted === 1 ? '' : 's'} deleted. Edit › Undo brings ${r.report.deleted === 1 ? 'it' : 'them'} back.`);
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const applyPaste = async () => {
    if (!pending) return;
    setApplying(true);
    try {
      await call('paste_cells', { row: pending.row, name: pending.name, text: pending.text, apply: true });
      const p = await call<RowsPage>('rows', { start: 0, count: Math.max(rows.length, PAGE) });
      setRows(p.rows);
      const added = pending.plan.new_cases;
      setPending(null);
      if (added > 0) onGrew?.(`Pasted; ${added} case${added === 1 ? '' : 's'} added.`);
      else onEdited?.();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setApplying(false);
    }
  };

  // The whole value, when the cell shows less of it: a rounded number, or text too long for the column.
  const full = (c: CellValue | undefined, shown: string) => {
    const r = raw(c);
    return r !== shown || shown.length > 12 ? r : undefined;
  };
  const show = (v: VariableInfo, c: CellValue): { text: string; cls: string } => {
    if (c === null) return { text: '', cls: 'miss' };
    if (typeof c === 'object') {
      // A user-missing code keeps its amber italics, and shows its label ("Prefers not to say") like any other code.
      const l = labels && typeof c.missing === 'number' ? v.value_labels.find((x) => x.value === c.missing) : undefined;
      return { text: l ? l.label : (c.text ?? String(c.missing)), cls: 'umiss' };
    }
    if (typeof c === 'number') {
      if (labels) {
        const l = v.value_labels.find((x) => x.value === c);
        if (l) return { text: l.label, cls: 'lbl' };
      }
      // At most four decimals on screen (4.1667, not 4.166666666666667); the full value is in the tooltip and the editor.
      return { text: Number.isInteger(c) ? String(c) : String(Number(c.toFixed(4))), cls: 'num' };
    }
    return { text: c, cls: '' };
  };

  return (
    <div className="gridwrap">
      <div className="gridbar">
        <label className="switch">
          <input type="checkbox" checked={labels} onChange={(e) => setLabels(e.target.checked)} />
          Show value labels
        </label>
        <label className="switch" title="Turn off to edit cells: double-click a cell, type, and press Enter; or select a cell and paste">
          <input type="checkbox" checked={browseOnly} onChange={(e) => (setBrowseOnly(e.target.checked), setEditing(null))} />
          Browse only
        </label>
        <label className="switch" title="A form showing one case: each variable, its value and whether it is missing">
          <input type="checkbox" checked={oneCase} onChange={(e) => setOneCase(e.target.checked)} />
          One case at a time
        </label>
        <button type="button" className="btn" onClick={() => setAdding(true)}>
          Add variable…
        </button>
        {dataset.variables.length > 1 && !oneCase && (
          <label className="field inline">
            <span>Freeze</span>
            <select value={fz} onChange={(e) => setFrozen(Number(e.target.value))} title="Keep the first columns in view while scrolling right">
              <option value={0}>No columns</option>
              {dataset.variables.slice(0, Math.min(6, dataset.variables.length - 1)).map((v, i) => (
                <option key={v.id} value={i + 1}>
                  {i === 0 ? v.name : `${dataset.variables[0].name} to ${v.name}`}
                </option>
              ))}
            </select>
          </label>
        )}
        {sel && (
          <span className="muted" aria-live="polite">
            {Math.abs(sel.r1 - sel.r0) + 1} × {Math.abs(sel.c1 - sel.c0) + 1} selected · Ctrl+C copies{browseOnly ? '' : ', Delete empties'}
          </span>
        )}
        {sel && !browseOnly && (
          <button type="button" className="btn" onClick={deleteCases} onBlur={() => setConfirmCases(false)} title="Removes the selected rows' cases from the data; Edit › Undo brings them back">
            {confirmCases ? `Delete ${Math.abs(sel.r1 - sel.r0) + 1} case${sel.r1 === sel.r0 ? '' : 's'}? Click again` : `Delete case${sel.r1 === sel.r0 ? '' : 's'} ${Math.min(sel.r0, sel.r1) + 1}${sel.r1 === sel.r0 ? '' : `–${Math.max(sel.r0, sel.r1) + 1}`}`}
          </button>
        )}
        <span className="muted">
          {dataset.rows.toLocaleString()} {dataset.rows === 1 ? 'case' : 'cases'} · {dataset.variables.length} {dataset.variables.length === 1 ? 'variable' : 'variables'} · empty cells are blank; <i>italic amber</i> values are user-missing codes
          {entryRow ? ' · type in the last row to add a case' : ''}
        </span>
      </div>
      {dataset.variables.length === 0 && (
        <div className="empty-state">
          <h2>No variables yet</h2>
          <p className="muted">Add a variable for each thing you measured, then type a case in each row.</p>
          <button type="button" className="btn primary" onClick={() => setAdding(true)}>
            Add a variable…
          </button>
        </div>
      )}
      {adding && <AddVariableDialog taken={dataset.variables.map((v) => v.name)} onAdd={addVariable} onClose={() => setAdding(false)} />}
      {bar && (
        <div className="findbar" role="search" aria-label={bar === 'find' ? 'Find in Data View' : 'Go to case or variable'} onKeyDown={(e) => e.key === 'Escape' && closeBar()}>
          {bar === 'find' ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                runFind();
              }}
            >
              <input ref={findRef} type="search" aria-label="Find" placeholder="Find a value" value={query} onChange={(e) => setQuery(e.target.value)} />
              <select aria-label="Look in" value={within} onChange={(e) => setWithin(e.target.value)}>
                <option value="">All variables</option>
                {dataset.variables.map((v) => (
                  <option key={v.id} value={v.name}>
                    {v.name}
                  </option>
                ))}
              </select>
              <label className="switch">
                <input type="checkbox" checked={whole} onChange={(e) => setWhole(e.target.checked)} />
                Whole cell
              </label>
              <button type="submit" className="btn">
                Find
              </button>
              {replacing && (
                <>
                  <input type="text" aria-label="Replace with" placeholder="Replace with (empty: missing)" value={withText} onChange={(e) => setWithText(e.target.value)} />
                  <button type="button" className="btn" disabled={!query.trim() || browseOnly} onClick={replaceOne} title={browseOnly ? 'Turn off Browse only to change data' : 'Replace the cell found, then find the next'}>
                    Replace
                  </button>
                  <button type="button" className="btn" disabled={!query.trim() || browseOnly} onClick={previewReplace} title={browseOnly ? 'Turn off Browse only to change data' : 'Every cell found, shown first'}>
                    Replace all…
                  </button>
                </>
              )}
              {found && (
                <>
                  <span className="muted" aria-live="polite">
                    {found.total === 0 ? 'Not found' : `${at + 1} of ${found.total.toLocaleString()}${found.total > found.matches.length ? ` (the first ${found.matches.length.toLocaleString()} can be stepped through)` : ''}`}
                  </span>
                  <button type="button" className="btn" disabled={!found.matches.length} onClick={() => step(-1)} aria-label="Previous match">
                    ‹
                  </button>
                  <button type="button" className="btn" disabled={!found.matches.length} onClick={() => step(1)} aria-label="Next match">
                    ›
                  </button>
                </>
              )}
            </form>
          ) : (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                goTo();
              }}
            >
              <input ref={gotoRef} inputMode="numeric" aria-label="Case number" placeholder={`Case (1 to ${dataset.rows})`} value={caseNo} onChange={(e) => setCaseNo(e.target.value)} />
              <select aria-label="Variable" value={gotoVar} onChange={(e) => setGotoVar(e.target.value)}>
                <option value="">Any variable</option>
                {dataset.variables.map((v) => (
                  <option key={v.id} value={v.name}>
                    {v.name}
                    {v.label ? ` (${v.label})` : ''}
                  </option>
                ))}
              </select>
              <button type="submit" className="btn">
                Go
              </button>
            </form>
          )}
          {bar === 'find' && !replacing && (
            <button type="button" className="btn" onClick={() => setReplacing(true)}>
              Replace…
            </button>
          )}
          <button type="button" className="btn" onClick={() => setBar(bar === 'find' ? 'goto' : 'find')}>
            {bar === 'find' ? 'Go to…' : 'Find…'}
          </button>
          <button type="button" className="iconbtn" aria-label="Close" onClick={closeBar}>
            ×
          </button>
        </div>
      )}
      {error && <div className="errbox" role="alert">{error}</div>}
      {oneCase && dataset.variables.length > 0 && <CaseForm dataset={dataset} browseOnly={browseOnly} onEdited={onEdited} />}
      <div className="gridscroll" hidden={dataset.variables.length === 0 || oneCase} onPaste={onPaste} onCopy={copyRange} ref={scrollRef} onScroll={(e) => {
        const sc = e.currentTarget;
        setView((v) => (v.top === sc.scrollTop && v.left === sc.scrollLeft ? v : { ...v, top: sc.scrollTop, left: sc.scrollLeft }));
      }}>
        <table className="dg" aria-label="Data View" aria-multiselectable="true" aria-rowcount={dataset.rows + 1 + (entryRow ? 1 : 0)} aria-colcount={dataset.variables.length + 1} style={{ width: sizes.rn + edges[edges.length - 1] }}>
          <colgroup>
            <col style={{ width: sizes.rn }} />
            {drawn.map((j, k) =>
              j < 0 ? <col key={`sp${k}`} style={{ width: -j }} /> : <col key={j} style={{ width: widths[j] }} />,
            )}
          </colgroup>
          <thead>
            <tr aria-rowindex={1}>
              <th className="rn" scope="col">
                #
              </th>
              {drawn.map((j, k) =>
                j < 0 ? (
                  <th key={`sp${k}`} className="sp" aria-hidden="true" />
                ) : (
                  <th key={dataset.variables[j].id} scope="col" title={dataset.variables[j].label || dataset.variables[j].name} aria-colindex={j + 2} className={j < frozen ? 'frozen' : undefined} style={j < frozen ? { left: sizes.rn + edges[j] } : undefined}>
                    {dataset.variables[j].name}
                    <small>{dataset.variables[j].label || ' '}</small>
                  </th>
                ),
              )}
            </tr>
          </thead>
          <tbody
            onFocus={(e) => {
              const c = cellAt(e);
              if (c && !browseOnly) setFocus(c);
            }}
            onMouseDown={(e) => {
              const c = cellAt(e);
              if (!c || e.button !== 0) return;
              dragging.current = true;
              setSel((s) => (e.shiftKey && s ? { ...s, r1: c.row, c1: c.col } : { r0: c.row, c0: c.col, r1: c.row, c1: c.col }));
            }}
            onMouseOver={(e) => {
              if (!dragging.current) return;
              const c = cellAt(e);
              if (c) setSel((s) => (s ? { ...s, r1: c.row, c1: c.col } : s));
            }}
            onDoubleClick={(e) => {
              const c = cellAt(e);
              if (c) startEdit(c.row, c.col);
            }}
            onKeyDown={onGridKey}
          >
            {r0 > 0 && (
              <tr className="sp" aria-hidden="true" style={{ height: r0 * sizes.row }}>
                <td colSpan={drawn.length + 1} />
              </tr>
            )}
            {rows.slice(r0, r1).map((r, k) => {
              const i = r0 + k;
              return (
                <tr key={i} className={out.has(i) ? 'r out' : 'r'} aria-rowindex={i + 2}>
                  <th className="rn" scope="row" title={out.has(i) ? 'Left out by Select Cases' : undefined}>
                    {i + 1}
                    {out.has(i) && <span className="sr-only"> (left out by Select Cases)</span>}
                  </th>
                  {drawn.map((j, n) => {
                    if (j < 0) return <td key={`sp${n}`} className="sp" aria-hidden="true" />;
                    const fz = j < frozen ? { left: sizes.rn + edges[j] } : undefined;
                    if (editing && editing.row === i && editing.col === j) {
                      return (
                        <td key={j} className={`editing${j < frozen ? ' frozen' : ''}`} style={fz} aria-colindex={j + 2}>
                          <input
                            autoFocus
                            className="cellinput"
                            aria-label={`Case ${i + 1}, ${dataset.variables[j].name}`}
                            value={editing.text}
                            onChange={(e) => setEditing({ ...editing, text: e.target.value })}
                            onBlur={commit}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') commit();
                              if (e.key === 'Escape') setEditing(null);
                            }}
                          />
                        </td>
                      );
                    }
                    const s = show(dataset.variables[j], r[j]);
                    const picked = inSel(i, j);
                    const here = target && target.row === i && target.col === j;
                    return (
                      <td
                        key={j}
                        data-cell={`${i}-${j}`}
                        aria-colindex={j + 2}
                        aria-current={here ? 'true' : undefined}
                        aria-selected={sel ? picked : undefined}
                        className={s.cls + (browseOnly ? '' : ' editable') + (here ? ' found' : '') + (picked ? ' sel' : '') + (j < frozen ? ' frozen' : '')}
                        style={fz}
                        tabIndex={browseOnly ? undefined : stopAt.row === i && stopAt.col === j ? 0 : -1}
                        title={full(r[j], s.text)}
                      >
                        {s.text}
                      </td>
                    );
                  })}
                </tr>
              );
            })}
            {r1 < rows.length && (
              <tr className="sp" aria-hidden="true" style={{ height: (rows.length - r1) * sizes.row }}>
                <td colSpan={drawn.length + 1} />
              </tr>
            )}
            {entryRow && (
              <tr className="r entry" aria-rowindex={rows.length + 2}>
                <th className="rn" scope="row" title="Type here to add a case">
                  +
                </th>
                {drawn.map((j, n) => {
                  if (j < 0) return <td key={`sp${n}`} className="sp" aria-hidden="true" />;
                  const v = dataset.variables[j];
                  const i = rows.length;
                  const fz = j < frozen ? { left: sizes.rn + edges[j] } : undefined;
                  if (editing && editing.row === i && editing.col === j) {
                    return (
                      <td key={j} className={`editing${j < frozen ? ' frozen' : ''}`} style={fz} aria-colindex={j + 2}>
                        <input
                          autoFocus
                          className="cellinput"
                          aria-label={`New case ${i + 1}, ${v.name}`}
                          value={editing.text}
                          onChange={(e) => setEditing({ ...editing, text: e.target.value })}
                          onBlur={commit}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') commit();
                            if (e.key === 'Escape') setEditing(null);
                          }}
                        />
                      </td>
                    );
                  }
                  return <td key={j} data-cell={`${i}-${j}`} aria-colindex={j + 2} aria-label={`New case, ${v.name}: type to add`} className={`editable miss${j < frozen ? ' frozen' : ''}`} style={fz} tabIndex={stopAt.row === i && stopAt.col === j ? 0 : -1} />;
                })}
              </tr>
            )}
          </tbody>
        </table>
        {rows.length < dataset.rows && (
          <div className="loadmore">
            <button type="button" className="btn" onClick={more}>
              Show {Math.min(PAGE, dataset.rows - rows.length)} more of {(dataset.rows - rows.length).toLocaleString()} remaining
            </button>
          </div>
        )}
      </div>
      {replacePlan && (
        <Modal
          title="Replace all"
          onClose={() => setReplacePlan(null)}
          width={640}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setReplacePlan(null)}>
                Cancel
              </button>
              <button type="button" className="btn primary" disabled={!replacePlan.total} onClick={replaceAll}>
                Replace {replacePlan.total.toLocaleString()}
              </button>
            </>
          }
        >
          <p>
            {replacePlan.total === 0 ? 'No cell can be replaced.' : `${replacePlan.total.toLocaleString()} cell${replacePlan.total === 1 ? '' : 's'} will change.`}
            {replacePlan.problems.length > 0 && ` ${replacePlan.problems.length} cell${replacePlan.problems.length === 1 ? ' matches but stays' : 's match but stay'} as ${replacePlan.problems.length === 1 ? 'it is' : 'they are'}: the new value doesn't fit the variable.`}
          </p>
          <div style={{ maxHeight: 300, overflow: 'auto' }}>
            <table className="designtable">
              <thead>
                <tr>
                  <th>Case</th>
                  <th>Variable</th>
                  <th>Now</th>
                  <th>After</th>
                </tr>
              </thead>
              <tbody>
                {replacePlan.changes.slice(0, 200).map((c, k) => (
                  <tr key={k}>
                    <td>{c.row + 1}</td>
                    <td>{c.name}</td>
                    <td>{c.old}</td>
                    <td>{c.new === '' ? <i>missing</i> : c.new}</td>
                  </tr>
                ))}
                {replacePlan.problems.slice(0, 50).map((c, k) => (
                  <tr key={`p${k}`} className="pasteproblem">
                    <td>{c.row + 1}</td>
                    <td>{c.name}</td>
                    <td>{c.old}</td>
                    <td className="fieldhint">stays: {c.why}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {replacePlan.changes.length > 200 && <p className="fieldhint">The first 200 of {replacePlan.total.toLocaleString()} are listed.</p>}
          <p className="fieldhint">In a text variable the matching part is replaced wherever it appears, ignoring capitals. In a numeric or date variable only a whole value is replaced (9 replaces 9, not the 9 in 99). Undo takes the whole replacement back.</p>
        </Modal>
      )}
      {pending && (
        <Modal
          title="Paste preview"
          onClose={() => setPending(null)}
          width={640}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setPending(null)}>
                Cancel
              </button>
              <button type="button" className="btn primary" disabled={applying || pending.plan.changes.every((c) => c.problem)} onClick={applyPaste}>
                {applying ? 'Pasting…' : 'Paste'}
              </button>
            </>
          }
        >
          <p>
            {pending.plan.changes.filter((c) => !c.problem).length} cell{pending.plan.changes.filter((c) => !c.problem).length === 1 ? '' : 's'} will change
            {pending.plan.new_cases > 0 && `, adding ${pending.plan.new_cases} case${pending.plan.new_cases === 1 ? '' : 's'} at the end`}.
            {pending.plan.problems > 0 && ` ${pending.plan.problems} value${pending.plan.problems === 1 ? ' is' : 's are'} not a number for a numeric variable and will be left as ${pending.plan.problems === 1 ? 'it is' : 'they are'}.`}
            {pending.plan.left_out > 0 && ` ${pending.plan.left_out} value${pending.plan.left_out === 1 ? '' : 's'} past the last variable will be left out.`}
          </p>
          <div style={{ maxHeight: 300, overflow: 'auto' }}>
            <table className="designtable">
              <thead>
                <tr>
                  <th>Case</th>
                  <th>Variable</th>
                  <th>Now</th>
                  <th>Pasted</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {pending.plan.changes.slice(0, 200).map((c, k) => (
                  <tr key={k} className={c.problem ? 'pasteproblem' : ''}>
                    <td>{c.row + 1}</td>
                    <td>{c.name}</td>
                    <td>{c.old ?? ''}</td>
                    <td>{c.new ?? ''}</td>
                    <td className="fieldhint">{c.problem ? 'left as it is: not a number' : ''}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {pending.plan.changes.length > 200 && <p className="fieldhint">The first 200 of {pending.plan.changes.length} cells are listed.</p>}
          <p className="fieldhint">The paste is recorded like any edit, so results that used the old values are marked out of date.</p>
        </Modal>
      )}
    </div>
  );
}

/** Data › Add variable: a new, empty variable at the end, numeric or text (manual entry). */
export function AddVariableDialog({ taken, onAdd, onClose }: { taken: string[]; onAdd: (name: string, text: boolean, label: string) => Promise<void>; onClose: () => void }) {
  const [name, setName] = useState(() => {
    let k = taken.length + 1;
    while (taken.includes(`var${k}`)) k += 1;
    return `var${k}`;
  });
  const [text, setText] = useState(false);
  const [label, setLabel] = useState('');
  const [error, setError] = useState<string | null>(null);
  const valid = /^\p{L}[\p{L}\p{N}_]{0,63}$/u.test(name.trim());
  const add = async () => {
    try {
      await onAdd(name.trim(), text, label.trim());
    } catch (e) {
      setError((e as Error).message);
    }
  };
  return (
    <Modal
      title="Add a variable"
      onClose={onClose}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" disabled={!valid} onClick={add}>
            Add
          </button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (valid) add();
        }}
        onKeyDown={(e) => {
          // Enter in either text box adds the variable (a form with two text boxes doesn't submit on its own).
          if (e.key === 'Enter' && (e.target as HTMLElement).tagName === 'INPUT' && (e.target as HTMLInputElement).type !== 'radio') {
            e.preventDefault();
            if (valid) add();
          }
        }}
      >
        <label className="field">
          <span>Name</span>
          <input autoFocus value={name} onChange={(e) => setName(e.target.value)} aria-invalid={!valid} aria-describedby="addvarhint" />
        </label>
        <p className="fieldhint" id="addvarhint">
          Start with a letter, then letters, digits and _ (at most 64).
        </p>
        <label className="field">
          <span>Label (optional)</span>
          <input value={label} onChange={(e) => setLabel(e.target.value)} />
        </label>
        <fieldset>
          <legend>It holds</legend>
          <label className="radio">
            <input type="radio" name="addvartype" checked={!text} onChange={() => setText(false)} />
            Numbers (codes like 1 and 2 count as numbers)
          </label>
          <label className="radio">
            <input type="radio" name="addvartype" checked={text} onChange={() => setText(true)} />
            Text
          </label>
        </fieldset>
        {error && (
          <div className="errbox" role="alert">
            {error}
          </div>
        )}
      </form>
    </Modal>
  );
}
