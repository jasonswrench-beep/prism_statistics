// File › Export › Contents and Disclosure… (SEC-02, CHART-03): what an export would contain, result by result, and the
// project's disclosure settings: counts below a threshold suppressed, and tables and charts of individual cases left out.
// The settings hold for every export (.docx, HTML, PDF, the reproduction package's documents) until they are changed.

import { useEffect, useState } from 'react';
import { call } from '../bridge';
import { Modal } from './Modal';

interface Contents {
  tables: number;
  charts: number;
  small_counts: number;
  case_tables: string[];
  case_charts: string[];
  paragraph: boolean;
}

interface Applied {
  suppressed: number;
  tables_left_out: number;
  charts_left_out: number;
  paragraph_left_out: boolean;
}

interface Row {
  id: number;
  title: string;
  contents: Contents;
  applied: Applied;
  notes: number;
}

interface Settings {
  min_count?: number | null;
  leave_out_cases?: boolean;
}

export function DisclosureDialog({ onClose, onChanged }: { onClose: () => void; onChanged: () => void }) {
  const [rows, setRows] = useState<Row[] | null>(null);
  const [suppress, setSuppress] = useState(false);
  const [k, setK] = useState('5');
  const [cases, setCases] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const show = (r: { disclosure: Settings; contents: Row[] }) => {
    setRows(r.contents);
    setSuppress(!!r.disclosure.min_count);
    if (r.disclosure.min_count) setK(String(r.disclosure.min_count));
    setCases(!!r.disclosure.leave_out_cases);
  };
  useEffect(() => {
    call<{ disclosure: Settings; contents: Row[] }>('export_contents', {})
      .then(show)
      .catch((e) => setError((e as Error).message));
  }, []);
  const save = async () => {
    setError(null);
    try {
      const r = await call<{ disclosure: Settings; contents: Row[] }>('disclosure_set', { min_count: suppress ? Number(k) : null, leave_out_cases: cases });
      show(r);
      setSaved('Saved. Every export from now on uses these settings.');
      onChanged();
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const total = (f: (r: Row) => number) => (rows ?? []).reduce((a, r) => a + f(r), 0);
  return (
    <Modal
      title="Contents and Disclosure"
      onClose={onClose}
      width={760}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Close
          </button>
          <button type="button" className="btn primary" onClick={save}>
            Save the settings
          </button>
        </>
      }
    >
      <p className="fieldhint" style={{ marginTop: 0 }}>
        What an export of the output would contain, before it leaves the program, and what to hold back. The settings are kept with the project and apply to every .docx, HTML and PDF export.
      </p>
      <fieldset>
        <legend>Disclosure control</legend>
        <label className="check">
          <input type="checkbox" checked={suppress} onChange={(e) => setSuppress(e.target.checked)} />
          <span>Suppress small counts: show any count of 1 or more below</span>
        </label>{' '}
        <input aria-label="Suppress counts below" inputMode="numeric" value={k} onChange={(e) => setK(e.target.value)} style={{ width: 56 }} disabled={!suppress} /> <span className="fieldhint">as “&lt; {k}” (a count of 0 stays)</span>
        <p className="fieldhint">Only the counts themselves are suppressed: a total or a percentage in the same table can sometimes give one back, and each table that was changed says so. A result with suppressed counts leaves out its paragraph, which may quote them, and its charts, whose bars can show them.</p>
        <label className="check">
          <input type="checkbox" checked={cases} onChange={(e) => setCases(e.target.checked)} />
          <span>Leave out tables and charts that show individual cases (scatterplots, dot plots, Q-Q and residual plots, box plots’ outliers, lists of values)</span>
        </label>
      </fieldset>
      {rows && rows.length === 0 && <p>There are no results to export yet.</p>}
      {rows && rows.length > 0 && (
        <table className="assigntable">
          <caption className="sr">What each result would put in an export</caption>
          <thead>
            <tr>
              <th scope="col">Result</th>
              <th scope="col">Tables, charts</th>
              <th scope="col">Small counts</th>
              <th scope="col">Individual cases</th>
              <th scope="col">With the settings saved</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const c = r.contents;
              const a = r.applied;
              const changes = [a.suppressed ? `${a.suppressed} suppressed` : '', a.tables_left_out + a.charts_left_out ? `${a.tables_left_out + a.charts_left_out} left out` : '', a.paragraph_left_out ? 'no paragraph' : ''].filter(Boolean);
              return (
                <tr key={r.id}>
                  <th scope="row">{r.title}</th>
                  <td>
                    {c.tables}, {c.charts}
                    {c.paragraph ? ', a paragraph' : ''}
                    {r.notes ? `, ${r.notes} note${r.notes === 1 ? '' : 's'}` : ''}
                  </td>
                  <td>{c.small_counts || 'none'}</td>
                  <td>{[...c.case_tables, ...c.case_charts].join(', ') || 'none'}</td>
                  <td>{changes.join(', ') || 'as it is'}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {rows && rows.length > 0 && (
        <p className="fieldhint">
          {total((r) => r.contents.small_counts)} small counts in all; {total((r) => r.contents.case_tables.length + r.contents.case_charts.length)} tables or charts show individual cases. “Small” counts are below the threshold above (5 when it is off).
        </p>
      )}
      {saved && (
        <p className="fieldhint" role="status">
          {saved}
        </p>
      )}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}
