// Guidance across analyses (GUIDE-03 to GUIDE-05), on the Output screen: running a check's remedy as a sensitivity
// analysis, adding tests to a testing family, and the families with their adjusted p values.

import { useEffect, useState } from 'react';
import { call } from '../bridge';
import type { OutputItem } from '../types';
import { Modal } from './Modal';

type Remedy = { key: string; label: string; reason: string };
type PField = { field: string; label: string; p: number };
export type Family = { name: string; method: string; method_words: string; members: { result: number; field: string; label: string; p: number | null; adjusted: number | null }[] };

const pText = (p: number | null) => (p === null ? '—' : p < 0.001 ? '< .001' : p.toFixed(3).replace(/^0/, ''));

/** A result's sensitivity analyses: the remedies its checks suggest, each run as its own analysis beside it. */
export function SensitivityButton({ item, onRan, say }: { item: OutputItem; onRan: () => void; say: (m: string) => void }) {
  const [open, setOpen] = useState(false);
  const [list, setList] = useState<Remedy[] | null>(null);
  useEffect(() => {
    if (open && list === null) call<Remedy[]>('remedies', { id: item.id }).then(setList, () => setList([]));
  }, [open, list, item.id]);
  const run = async (r: Remedy) => {
    setOpen(false);
    try {
      await call('sensitivity', { id: item.id, remedy: r.key });
      say(`${r.label} ran as a sensitivity analysis; it is right after the original.`);
      onRan();
    } catch (e) {
      say((e as Error).message);
    }
  };
  return (
    <span className="menuwrap">
      <button type="button" className="btn ghost editsettings" aria-expanded={open} onClick={() => setOpen((o) => !o)} title="Run a check's suggested remedy as a separate analysis beside this one">
        Sensitivity…
      </button>
      {open && (
        <div className="popmenu" role="menu" aria-label="Sensitivity analyses">
          {list === null && <p className="muted">Looking…</p>}
          {list?.length === 0 && <p className="muted">No check of this result suggests another analysis.</p>}
          {list?.map((r) => (
            <button key={r.key} type="button" role="menuitem" onClick={() => run(r)}>
              <b>{r.label}</b>
              <small>{r.reason}</small>
            </button>
          ))}
        </div>
      )}
    </span>
  );
}

/** Adds one result's tests to a testing family, new or existing. */
export function FamilyDialog({ item, families, onClose, onSaved }: { item: OutputItem; families: Family[]; onClose: () => void; onSaved: () => void }) {
  const [fields, setFields] = useState<PField[] | null>(null);
  // The family this result is already in, if any; otherwise a new one (an existing family is picked from the list, not
  // assumed, so tests don't land in the wrong one).
  const holding = families.find((f) => f.members.some((m) => m.result === item.id));
  const [name, setName] = useState(holding?.name ?? (families.length ? '' : 'Primary hypotheses'));
  const existing = families.find((f) => f.name === name.trim());
  const [method, setMethod] = useState(existing?.method ?? 'holm');
  // The adjustment shown is the named family's own; a new name starts at Holm.
  useEffect(() => setMethod(existing?.method ?? 'holm'), [existing?.name, existing?.method]);
  const [picked, setPicked] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    call<PField[]>('p_values', { id: item.id }).then(
      (f) => {
        setFields(f);
        const mine = (holding?.members ?? []).filter((m) => m.result === item.id).map((m) => m.field);
        setPicked(mine.length ? mine : f.slice(0, 1).map((x) => x.field));
      },
      (e: Error) => setError(e.message),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [item.id]);
  const save = async () => {
    const kept = (existing?.members ?? []).filter((m) => m.result !== item.id || !picked.includes(m.field)).map((m) => [m.result, m.field]);
    const members = [...kept, ...picked.map((f) => [item.id, f])];
    try {
      await call('family_save', { name: name.trim(), method, members });
      onSaved();
    } catch (e) {
      setError((e as Error).message);
    }
  };
  return (
    <Modal
      title="Add to a testing family"
      onClose={onClose}
      width={600}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" disabled={!picked.length || !name.trim()} onClick={save}>
            Save the family
          </button>
        </>
      }
    >
      <p className="fieldhint" style={{ marginTop: 0 }}>
        A testing family is a set of tests whose p values are adjusted together, across results, because they answer one question. Each adjusted p value is shown under its result and in exports.
      </p>
      <label className="field">
        <span>Family</span>
        <input list="familyNames" value={name} placeholder={families.length ? 'Pick a family or name a new one' : undefined} onChange={(e) => setName(e.target.value)} />
        <datalist id="familyNames">
          {families.map((f) => (
            <option key={f.name} value={f.name} />
          ))}
        </datalist>
      </label>
      {existing && (
        <p className="fieldhint">
          It holds {existing.members.length} test{existing.members.length === 1 ? '' : 's'} already; these are added, and the family keeps the adjustment chosen below.
        </p>
      )}
      {!existing && picked.length === 1 && <p className="fieldhint">A family can start with one test. Add the others from their own results with Family…; nothing is adjusted until it holds two.</p>}
      <label className="field">
        <span>Adjustment</span>
        <select value={method} onChange={(e) => setMethod(e.target.value)}>
          <option value="holm">Holm (default)</option>
          <option value="bonferroni">Bonferroni</option>
          <option value="hochberg">Hochberg</option>
          <option value="bh">Benjamini-Hochberg (false discovery rate)</option>
        </select>
      </label>
      <fieldset>
        <legend>Tests from {item.bundle.title}</legend>
        {fields === null && !error && <p className="muted">Looking…</p>}
        {fields?.length === 0 && <p className="muted">This result has no p value.</p>}
        {fields?.map((f) => (
          <label key={f.field} className="check">
            <input type="checkbox" checked={picked.includes(f.field)} onChange={(e) => setPicked((x) => (e.target.checked ? [...x, f.field] : x.filter((k) => k !== f.field)))} />
            <span>
              {f.label} <span className="fieldhint"><i>p</i> {f.p !== null && f.p < 0.001 ? '' : '= '}{pText(f.p)}</span>
            </span>
          </label>
        ))}
      </fieldset>
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
    </Modal>
  );
}

/** The testing families with each test's p value and adjusted p value. */
export function FamiliesCard({ families, onChanged }: { families: Family[]; onChanged: () => void }) {
  if (!families.length) return null;
  const remove = async (f: Family) => {
    await call('family_save', { name: f.name, method: f.method, members: [] });
    onChanged();
  };
  return (
    <section className="card" style={{ padding: 14 }} aria-labelledby="familiesHead">
      <h2 id="familiesHead" style={{ fontSize: 16, margin: '0 0 8px' }}>
        Testing families
      </h2>
      {families.map((f) => (
        <div key={f.name} style={{ marginBottom: 10 }}>
          <b>{f.name}</b> <span className="fieldhint">{f.method_words}, {f.members.length} tests</span>{' '}
          <button type="button" className="btn ghost" onClick={() => remove(f)}>
            Remove the family
          </button>
          <table className="designtable">
            <thead>
              <tr>
                <th scope="col">Test</th>
                <th scope="col">p</th>
                <th scope="col">Adjusted p</th>
              </tr>
            </thead>
            <tbody>
              {f.members.map((m) => (
                <tr key={`${m.result}-${m.field}`}>
                  <td>{m.label}</td>
                  <td>{pText(m.p)}</td>
                  <td>{pText(m.adjusted)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ))}
    </section>
  );
}
