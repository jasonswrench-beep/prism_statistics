// Data View, one case at a time (ACC-03): a plain form that a screen reader reads in order: each variable's name and
// label, its value (with its value label), and whether it is missing and how (an empty cell, or a missing-value code).
// The case number is announced as it changes. With Browse only off, each value can be edited here too.

import { useEffect, useRef, useState } from 'react';
import { call } from '../bridge';
import type { CellValue, DatasetInfo, RowsPage, VariableInfo } from '../types';

/** A value in words, as a screen reader should hear it: the label with the code, and the kind of missing. */
export function spoken(v: VariableInfo, c: CellValue): { value: string; status: string } {
  if (c === null) return { value: '', status: 'missing (empty)' };
  if (typeof c === 'object') {
    const code = c.text ?? String(c.missing);
    const label = typeof c.missing === 'number' ? v.value_labels.find((l) => l.value === c.missing)?.label : undefined;
    return { value: label ? `${code} (${label})` : code, status: 'missing (a missing-value code)' };
  }
  if (typeof c === 'number') {
    const label = v.value_labels.find((l) => l.value === c)?.label;
    return { value: label ? `${c} (${label})` : String(c), status: '' };
  }
  return { value: c, status: '' };
}

export function CaseForm({ dataset, browseOnly, onEdited }: { dataset: DatasetInfo; browseOnly: boolean; onEdited?: () => void }) {
  const [row, setRow] = useState(0);
  const [cells, setCells] = useState<CellValue[] | null>(null);
  const [goto, setGoto] = useState('1');
  const [error, setError] = useState<string | null>(null);
  const [edits, setEdits] = useState<Record<number, string>>({});
  const heading = useRef<HTMLHeadingElement>(null);
  const n = dataset.rows;

  useEffect(() => {
    if (n === 0) return setCells(null);
    let live = true;
    call<RowsPage>('rows', { start: row, count: 1 }).then(
      (p) => live && (setCells(p.rows[0] ?? null), setEdits({}), setError(null)),
      (e: Error) => live && setError(e.message),
    );
    setGoto(String(row + 1));
    return () => {
      live = false;
    };
  }, [row, dataset, n]);

  const go = (r: number) => {
    const next = Math.max(0, Math.min(n - 1, r));
    setRow(next);
    window.setTimeout(() => heading.current?.focus(), 0);
  };
  const save = async (j: number) => {
    const text = edits[j];
    if (text === undefined) return;
    try {
      const p = await call<RowsPage>('set_cell', { row, name: dataset.variables[j].name, value: text });
      setCells(p.rows[0]);
      setEdits((e) => {
        const { [j]: _, ...rest } = e;
        return rest;
      });
      setError(null);
      onEdited?.();
    } catch (e) {
      setError((e as Error).message);
    }
  };

  if (n === 0) return <p className="muted">There are no cases yet.</p>;
  return (
    <section className="caseform" aria-labelledby="caseHead">
      <div className="casenav" role="toolbar" aria-label="Move between cases">
        <button type="button" className="btn" onClick={() => go(0)} disabled={row === 0}>
          First
        </button>
        <button type="button" className="btn" onClick={() => go(row - 1)} disabled={row === 0}>
          Previous case
        </button>
        <button type="button" className="btn" onClick={() => go(row + 1)} disabled={row >= n - 1}>
          Next case
        </button>
        <button type="button" className="btn" onClick={() => go(n - 1)} disabled={row >= n - 1}>
          Last
        </button>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            const k = Number(goto);
            if (Number.isInteger(k) && k >= 1 && k <= n) go(k - 1);
            else setError(`Type a case number from 1 to ${n}.`);
          }}
        >
          <label className="field inline">
            <span>Case</span>
            <input inputMode="numeric" value={goto} onChange={(e) => setGoto(e.target.value)} style={{ width: 80 }} />
          </label>{' '}
          <button type="submit" className="btn">
            Go
          </button>
        </form>
      </div>
      <h2 id="caseHead" ref={heading} tabIndex={-1} aria-live="polite">
        Case {row + 1} of {n.toLocaleString()}
      </h2>
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
      {cells && (
        <table className="designtable caseform-table">
          <caption className="sr-only">
            The values of case {row + 1}: each variable, its value and whether it is missing
          </caption>
          <thead>
            <tr>
              <th scope="col">Variable</th>
              <th scope="col">Value</th>
              <th scope="col">Missing</th>
            </tr>
          </thead>
          <tbody>
            {dataset.variables.map((v, j) => {
              const s = spoken(v, cells[j]);
              const editing = edits[j] !== undefined;
              return (
                <tr key={v.id}>
                  <th scope="row">
                    {v.name}
                    {v.label ? <small>{v.label}</small> : null}
                  </th>
                  <td>
                    {browseOnly ? (
                      s.value || <span className="muted">(none)</span>
                    ) : (
                      <input
                        aria-label={`${v.label || v.name}, case ${row + 1}${s.status ? `, ${s.status}` : ''}`}
                        value={editing ? edits[j] : typeof cells[j] === 'object' && cells[j] !== null ? ((cells[j] as { text?: string; missing?: number }).text ?? String((cells[j] as { missing?: number }).missing)) : (cells[j] ?? '').toString()}
                        onChange={(e) => setEdits((x) => ({ ...x, [j]: e.target.value }))}
                        onBlur={() => save(j)}
                        onKeyDown={(e) => e.key === 'Enter' && save(j)}
                      />
                    )}
                  </td>
                  <td>{s.status || 'no'}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </section>
  );
}
