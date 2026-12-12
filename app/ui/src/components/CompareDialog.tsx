// Output › Compare versions (SCR07): a result beside another version of the same analysis, or beside a fresh run on
// the data as they are now. Settings that differ, the data each was made from, the cases each used, and every number
// that changed, table by table.

import { useEffect, useState } from 'react';
import { call } from '../bridge';
import type { OutputItem } from '../types';
import { ANALYSES, dialogFor } from '../analyses';
import { Modal } from './Modal';

/** A setting as the dialog names it ("Estimator", "Welch's t test"), when the dialog has an option of that key; the
 * raw key and value otherwise. Hyphen-minus in numbers becomes a true minus. */
function settingWords(item: OutputItem, key: string, a: string, b: string): { name: string; a: string; b: string } {
  const def = ANALYSES[dialogFor(item.command, item.args)];
  const opt = def?.options.find((o) => o.key === key);
  const value = (v: string) => {
    const choice = opt && 'choices' in opt ? opt.choices.find((c) => c.value === v) : undefined;
    if (choice) return choice.label;
    if (opt?.type === 'toggle' && (v === 'true' || v === 'false')) return v === 'true' ? 'On' : 'Off';
    return v.replace(/(^|[\s,(\[])-(?=\d)/g, '$1\u2212');
  };
  return { name: opt?.label ?? key.replace(/[._]/g, ' '), a: value(a), b: value(b) };
}

interface Side {
  label: string;
  title: string;
  made_from: string | null;
}
interface TableDiff {
  title: string;
  missing?: 'a' | 'b';
  changed?: { row: string; column: string; a: string; b: string }[];
  only_a?: string[];
  only_b?: string[];
  columns_only_a?: string[];
  columns_only_b?: string[];
}
interface Comparison {
  a: Side;
  b: Side;
  same_numbers: boolean;
  settings: { setting: string; a: string; b: string }[];
  cases: { a: { analyzed: number; total: number }; b: { analyzed: number; total: number } };
  status: { a: string; b: string };
  method_version: { a: number; b: number };
  tables: TableDiff[];
  /** Two models with a log-likelihood and a parameter count (IRT, say): the likelihood-ratio test between them. */
  likelihood_ratio?: { text: string };
}

export function CompareDialog({ item, items, onClose }: { item: OutputItem; items: OutputItem[]; onClose: () => void }) {
  // Other versions of the same analysis. The default is the latest of them when there is one, else a fresh run, which
  // every result has but which runs the whole analysis again (minutes for some models).
  const others = items.filter((x) => x.id !== item.id && x.command === item.command && x.bundle.method_id === item.bundle.method_id);
  const [with_, setWith] = useState<string>(others.length ? String(others[others.length - 1].id) : 'now');
  const [c, setC] = useState<Comparison | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setC(null);
    setError(null);
    call<Comparison>('compare_results', with_ === 'now' ? { a: item.id } : { a: item.id, b: Number(with_) }).then(
      (r) => live && setC(r),
      (e: Error) => live && setError(e.message),
    );
    return () => {
      live = false;
    };
  }, [item.id, with_]);

  return (
    <Modal
      title={`Compare: ${item.bundle.title}`}
      onClose={onClose}
      width={760}
      footer={
        <button type="button" className="btn primary" onClick={onClose}>
          Close
        </button>
      }
    >
      <label className="field">
        <span>Compare result {item.id} with</span>
        <select value={with_} onChange={(e) => setWith(e.target.value)} style={{ maxWidth: '100%', minWidth: 0 }}>
          <option value="now">A fresh run on the data as they are now</option>
          {others.map((o) => (
            <option key={o.id} value={String(o.id)}>
              Result {o.id}: {o.bundle.title}
              {o.made_from ? ` (${o.made_from})` : ''}
            </option>
          ))}
        </select>
      </label>
      {others.length === 0 && <p className="fieldhint">No other result of this analysis is in the output. Duplicate a result to keep a version while you change the other.</p>}
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
      {!c && !error && <p className="muted">{with_ === 'now' ? 'Running the analysis again on the data as they are now, then comparing… Some models take minutes.' : 'Comparing…'}</p>}
      {c && (
        <div className="compare" aria-live="polite">
          <p className={c.same_numbers ? 'callout ok' : 'callout warn'} style={{ margin: '8px 0' }}>
            {c.same_numbers ? 'The numbers are the same.' : `The numbers differ${c.tables.length ? ` in ${c.tables.length} table${c.tables.length === 1 ? '' : 's'}` : ''}.`}
            {c.settings.length === 0 ? ' The settings are the same.' : ` ${c.settings.length} setting${c.settings.length === 1 ? ' differs' : 's differ'}.`}
          </p>
          {c.likelihood_ratio && <p className="fieldhint">{c.likelihood_ratio.text}</p>}
          <table className="designtable">
            <caption className="sr-only">The two versions</caption>
            <thead>
              <tr>
                <th scope="col" />
                <th scope="col">{c.a.label}</th>
                <th scope="col">{c.b.label}</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <th scope="row">Data</th>
                <td>{c.a.made_from ?? 'not recorded'}</td>
                <td>{c.b.made_from ?? 'not recorded'}</td>
              </tr>
              <tr>
                <th scope="row">Cases analyzed</th>
                <td>
                  {c.cases.a.analyzed} of {c.cases.a.total}
                </td>
                <td>
                  {c.cases.b.analyzed} of {c.cases.b.total}
                </td>
              </tr>
              {c.status.a !== c.status.b && (
                <tr>
                  <th scope="row">Status</th>
                  <td>{c.status.a}</td>
                  <td>{c.status.b}</td>
                </tr>
              )}
              {c.method_version.a !== c.method_version.b && (
                <tr>
                  <th scope="row">Method version</th>
                  <td>{c.method_version.a}</td>
                  <td>{c.method_version.b}</td>
                </tr>
              )}
              {c.settings.map((s) => {
                const w = settingWords(item, s.setting, s.a, s.b);
                return (
                  <tr key={s.setting}>
                    <th scope="row">Setting: {w.name}</th>
                    <td>{w.a}</td>
                    <td>{w.b}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {c.tables.map((t, i) => (
            <section key={i} className="comparetable">
              <h3>{t.title}</h3>
              {t.missing && <p className="fieldhint">Only {t.missing === 'a' ? c.b.label.toLowerCase() : c.a.label.toLowerCase()} has this table.</p>}
              {!!t.changed?.length && (
                <table className="designtable">
                  <caption className="sr-only">Numbers that differ in {t.title}</caption>
                  <thead>
                    <tr>
                      <th scope="col">Row</th>
                      <th scope="col">Column</th>
                      <th scope="col">{c.a.label}</th>
                      <th scope="col">{c.b.label}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {t.changed.slice(0, 200).map((d, k) => (
                      <tr key={k}>
                        <td>{d.row}</td>
                        <td>{d.column}</td>
                        <td>{d.a}</td>
                        <td>{d.b}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
              {(t.changed?.length ?? 0) > 200 && <p className="fieldhint">The first 200 of {t.changed?.length} differences are listed.</p>}
              {!!t.only_a?.length && <p className="fieldhint">Rows only in {c.a.label.toLowerCase()}: {t.only_a.join(', ')}.</p>}
              {!!t.only_b?.length && <p className="fieldhint">Rows only in {c.b.label.toLowerCase()}: {t.only_b.join(', ')}.</p>}
              {!!t.columns_only_a?.length && <p className="fieldhint">Columns only in {c.a.label.toLowerCase()}: {t.columns_only_a.join(', ')}.</p>}
              {!!t.columns_only_b?.length && <p className="fieldhint">Columns only in {c.b.label.toLowerCase()}: {t.columns_only_b.join(', ')}.</p>}
            </section>
          ))}
          <p className="fieldhint">Numbers are compared unrounded; a difference smaller than one part in a billion counts as the same.</p>
        </div>
      )}
    </Modal>
  );
}
