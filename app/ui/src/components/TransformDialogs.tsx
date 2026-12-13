// Transform › Compute Variable…, Recode…, and Scale Score…: changes that make new variables from old ones. Each is
// recorded like any other change, so results that used the old values are marked out of date.

import { useEffect, useMemo, useRef, useState } from 'react';
import { call } from '../bridge';
import { drawsRandom, FUNCTIONS, type FormulaFunction } from '../formulas';
import type { DatasetInfo } from '../types';
import { Modal } from './Modal';

export type Done = (message: string) => void;
type Report = { report: { names: string[]; valid: number; missing: number; unreadable?: [number, string] | null } };

const said = (r: Report) =>
  `${r.report.names.join(', ')}: ${r.report.valid} cases with a value, ${r.report.missing} missing.${r.report.unreadable ? ` ${r.report.unreadable[0]} value${r.report.unreadable[0] === 1 ? '' : 's'} couldn't be read as a date, such as "${r.report.unreadable[1]}"; ${r.report.unreadable[0] === 1 ? 'it was' : 'they were'} left missing.` : ''}`;

export function Footer({ onClose, onRun, disabled, running, action }: { onClose: () => void; onRun: () => void; disabled: boolean; running: boolean; action: string }) {
  return (
    <>
      <button type="button" className="btn" onClick={onClose}>
        Cancel
      </button>
      <button type="button" className="btn primary" disabled={disabled || running} onClick={onRun}>
        {running ? 'Working…' : action}
      </button>
    </>
  );
}

/** A list of variables to tick. */
export function Pick({ dataset, chosen, onChange, numericOnly, label }: { dataset: DatasetInfo; chosen: string[]; onChange: (v: string[]) => void; numericOnly?: boolean; label: string }) {
  // Dates are numbers underneath, but scaling, reversing or summing them means nothing: numeric lists leave them out.
  const vars = dataset.variables.filter((v) => !numericOnly || (v.type === 'numeric' && !v.date));
  return (
    <fieldset className="pickbox" style={{ maxHeight: 180, overflowY: 'auto', border: '1px solid var(--line, #ccc)', padding: 8 }}>
      <legend className="fieldlabel">{label}</legend>
      {vars.map((v) => (
        <label key={v.name} className="check" style={{ display: 'block' }}>
          <input type="checkbox" checked={chosen.includes(v.name)} onChange={(e) => onChange(e.target.checked ? [...chosen, v.name] : chosen.filter((c) => c !== v.name))} /> {v.name}
          {v.label ? <span className="fieldhint"> {v.label}</span> : null}
        </label>
      ))}
    </fieldset>
  );
}

export function useRun(onDone: Done, onClose: () => void) {
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const run = async (command: string, args: unknown) => {
    setRunning(true);
    setError(null);
    try {
      const r = await call<Report>(command, args);
      onDone(said(r));
      onClose();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setRunning(false);
    }
  };
  return { error, running, run };
}

type ComputePreview = { rows: { row: number; old: string | null; new: string | null }[]; cases: number; valid: number; missing: number; changed: number | null; exists: boolean; text: boolean; seed: number | null };

/** A seed for random draws, chosen when a formula first draws; below 2^53 so it survives JSON and scripts. */
const freshSeed = () => Math.floor(Math.random() * 2 ** 31) * 1000 + Math.floor(Math.random() * 1000);

export function ComputeDialog({ dataset, onClose, onDone, onPaste }: { dataset: DatasetInfo; onClose: () => void; onDone: Done; onPaste?: (command: string, args: unknown) => void }) {
  const [target, setTarget] = useState('');
  const [formula, setFormula] = useState('');
  const [label, setLabel] = useState('');
  const [replace, setReplace] = useState(false);
  const [group, setGroup] = useState<FormulaFunction['group']>('Arithmetic');
  const [picked, setPicked] = useState<string>('abs');
  const [seedText, setSeedText] = useState(() => String(freshSeed()));
  const [preview, setPreview] = useState<ComputePreview | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const formulaRef = useRef<HTMLTextAreaElement>(null);
  const { error, running, run } = useRun(onDone, onClose);
  const exists = dataset.variables.some((v) => v.name === target.trim());
  const random = drawsRandom(formula);
  const seedOk = /^\d{1,15}$/.test(seedText.trim());
  const seed = random && seedOk ? Number(seedText.trim()) : null;
  const args = { target: target.trim(), formula, label: label || null, replace, ...(seed !== null ? { seed } : {}) };
  // The preview follows the formula as it is typed: the first cases' new values, before anything changes (SCR04).
  useEffect(() => {
    setPreview(null);
    setPreviewError(null);
    if (!formula.trim() || !target.trim() || (random && !seedOk)) return;
    let live = true;
    const t = window.setTimeout(() => {
      call<ComputePreview>('compute_preview', args).then(
        (p) => live && setPreview(p),
        (e: Error) => live && setPreviewError(e.message),
      );
    }, 300);
    return () => {
      live = false;
      window.clearTimeout(t);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [formula, target, replace, seedText]);
  /** Puts text into the formula where the cursor is. */
  const insert = (text: string) => {
    const el = formulaRef.current;
    const at = el ? el.selectionStart : formula.length;
    const to = el ? el.selectionEnd : formula.length;
    const next = formula.slice(0, at) + text + formula.slice(to);
    setFormula(next);
    window.setTimeout(() => {
      el?.focus();
      el?.setSelectionRange(at + text.length, at + text.length);
    }, 0);
  };
  const fn = FUNCTIONS.find((f) => f.name === picked);
  const groups = [...new Set(FUNCTIONS.map((f) => f.group))];
  return (
    <Modal
      title="Compute Variable"
      onClose={onClose}
      width={820}
      footer={
        <>
          {onPaste && (
            <button type="button" className="btn" disabled={!target.trim() || !formula.trim()} onClick={() => onPaste('compute_variable', args)} title="Add this change to the script without making it">
              Paste
            </button>
          )}
          <Footer onClose={onClose} onRun={() => run('compute_variable', args)} disabled={!target.trim() || !formula.trim() || (exists && !replace) || (random && !seedOk) || !!previewError} running={running} action={exists ? 'Replace values' : 'Compute'} />
        </>
      }
    >
      <div className="computegrid">
        <div>
          <label className="fieldlabel" htmlFor="cTarget">
            Target variable
          </label>
          <input id="cTarget" className="textinput" autoFocus value={target} onChange={(e) => setTarget(e.target.value)} />
          {exists && (
            <label className="check">
              <input type="checkbox" checked={replace} onChange={(e) => setReplace(e.target.checked)} /> {target.trim()} exists: replace its values
            </label>
          )}
          <label className="fieldlabel" htmlFor="cFormula">
            Formula <span className="fieldhint">R’s syntax: (pre + post) / 2, log(income + 1), ifelse(age &gt;= 18, 1, 0)</span>
          </label>
          <textarea id="cFormula" ref={formulaRef} className="textinput" rows={3} value={formula} onChange={(e) => setFormula(e.target.value)} style={{ fontFamily: 'var(--mono, monospace)' }} aria-describedby="cFormulaRules" />
          <div className="fieldhint" id="cFormulaRules">
            User-missing codes count as missing, and a missing value makes the result missing (except in the row functions and is.na). True and false become 1 and 0. A name with spaces goes in backticks: `my score`.
          </div>
          <label className="fieldlabel" htmlFor="cVars">
            Variables <span className="fieldhint">double-click to add one</span>
          </label>
          <select id="cVars" className="listbox" size={5} onDoubleClick={(e) => insert((e.target as HTMLSelectElement).value)} onKeyDown={(e) => e.key === 'Enter' && insert((e.target as HTMLSelectElement).value)}>
            {dataset.variables.map((v) => (
              <option key={v.id} value={/^[\p{L}][\p{L}\p{N}_.]*$/u.test(v.name) ? v.name : `\`${v.name}\``}>
                {v.name}
                {v.label ? ` (${v.label})` : ''}
              </option>
            ))}
          </select>
          {random && (
            <div className="field" style={{ marginTop: 8 }}>
              <label className="fieldlabel" htmlFor="cSeed">
                Random seed <span className="fieldhint">kept with the change, so the same draws come again</span>
              </label>
              <span style={{ display: 'flex', gap: 8 }}>
                <input id="cSeed" className="textinput" inputMode="numeric" value={seedText} onChange={(e) => setSeedText(e.target.value)} aria-invalid={!seedOk} style={{ width: 200 }} />
                <button type="button" className="btn" onClick={() => setSeedText(String(freshSeed()))}>
                  New seed
                </button>
              </span>
              {!seedOk && <div className="inline-err">A seed is a whole number of up to 15 digits.</div>}
              <p className="fieldhint">Drawn by SplitMix64 (PrismStatistics random draws, version 1). R's generators give other numbers, so the R script doesn't draw them again.</p>
            </div>
          )}
          <label className="fieldlabel" htmlFor="cLabel">
            Label <span className="fieldhint">optional</span>
          </label>
          <input id="cLabel" className="textinput" value={label} onChange={(e) => setLabel(e.target.value)} />
        </div>
        <div className="functions" role="group" aria-label="Functions">
          <label className="fieldlabel" htmlFor="cGroup">
            Functions
          </label>
          <select id="cGroup" value={group} onChange={(e) => (setGroup(e.target.value as FormulaFunction['group']), setPicked(FUNCTIONS.find((f) => f.group === e.target.value)?.name ?? ''))}>
            {groups.map((g) => (
              <option key={g}>{g}</option>
            ))}
          </select>
          <select className="listbox" size={7} aria-label={`${group} functions`} value={picked} onChange={(e) => setPicked(e.target.value)} onDoubleClick={() => fn && insert(`${fn.name}(`)}>
            {FUNCTIONS.filter((f) => f.group === group).map((f) => (
              <option key={f.name} value={f.name}>
                {f.usage}
              </option>
            ))}
          </select>
          {fn && (
            <div className="fnhelp" aria-live="polite">
              <b>{fn.usage}</b>
              <p>{fn.does}</p>
              <p>
                Example: <code>{fn.example}</code>
              </p>
              <span style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                <button type="button" className="btn" onClick={() => insert(`${fn.name}(`)}>
                  Insert {fn.name}(
                </button>
                <button type="button" className="btn ghost" onClick={() => setFormula(fn.example)}>
                  Use the example
                </button>
              </span>
            </div>
          )}
        </div>
      </div>
      <h3 className="previewhead">Preview</h3>
      {previewError && (
        <div className="errbox" role="alert">
          {previewError}
          {/\bln\s*\(/.test(formula) ? ' The natural logarithm is log(x); log10(x) and log2(x) give the other bases.' : ''} Nothing has changed.
        </div>
      )}
      {!preview && !previewError && <p className="fieldhint">Give a target and a formula to see the first cases' new values here before anything changes.</p>}
      {preview && (
        <>
          <p className="fieldhint" aria-live="polite">
            {preview.valid.toLocaleString()} of {preview.cases.toLocaleString()} cases get a value{preview.missing ? `; ${preview.missing.toLocaleString()} stay missing` : ''}
            {preview.changed !== null ? `; ${preview.changed.toLocaleString()} change from what ${target.trim()} holds now` : ''}. {preview.text ? 'The result is text.' : 'The result is numeric.'}
          </p>
          <div className="previewtable">
            <table className="designtable">
              <caption className="sr-only">The first cases: their values now and after the change</caption>
              <thead>
                <tr>
                  <th scope="col">Case</th>
                  {preview.exists && <th scope="col">{target.trim()} now</th>}
                  <th scope="col">{preview.exists ? 'After' : target.trim()}</th>
                </tr>
              </thead>
              <tbody>
                {preview.rows.map((r) => (
                  <tr key={r.row} className={preview.exists && r.old !== r.new ? 'changed' : undefined}>
                    <td>{r.row + 1}</td>
                    {preview.exists && <td className={r.old === null ? 'miss' : undefined}>{r.old ?? 'missing'}</td>}
                    <td className={r.new === null ? 'miss' : undefined}>{r.new ?? 'missing'}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
      {error && <div className="errbox" role="alert">{error}</div>}
    </Modal>
  );
}

type FromKind = 'value' | 'range' | 'missing' | 'else';
type ToKind = 'value' | 'missing' | 'copy';
type RuleRow = { from: FromKind; a: string; b: string; to: ToKind; v: string; label: string };

export function RecodeDialog({ dataset, onClose, onDone, onPaste }: { dataset: DatasetInfo; onClose: () => void; onDone: Done; onPaste?: (command: string, args: unknown) => void }) {
  const [vars, setVars] = useState<string[]>([]);
  const [intoNew, setIntoNew] = useState(true);
  const [names, setNames] = useState('');
  const [rules, setRules] = useState<RuleRow[]>([{ from: 'value', a: '', b: '', to: 'value', v: '', label: '' }]);
  const { error, running, run } = useRun(onDone, onClose);
  const into = names.split(/[,\s]+/).filter(Boolean);
  const num = (s: string) => (s.trim() === '' ? null : Number(s));
  const problem = useMemo(() => {
    if (!vars.length) return 'Choose at least one variable.';
    if (intoNew && into.length !== vars.length) return `Give ${vars.length} new name${vars.length === 1 ? '' : 's'}, one for each variable.`;
    for (const r of rules) {
      if (r.from === 'value' && !Number.isFinite(num(r.a) ?? NaN)) return 'Each old value must be a number.';
      if (r.from === 'range' && num(r.a) === null && num(r.b) === null) return 'A range needs at least one end.';
      if (r.to === 'value' && !Number.isFinite(num(r.v) ?? NaN)) return 'Each new value must be a number.';
    }
    return null;
  }, [vars, intoNew, into.length, rules]);
  const args = {
    variables: vars,
    into: intoNew ? into : null,
    rules: rules.map((r) => ({
      from: r.from === 'value' ? { kind: 'value', value: num(r.a) } : r.from === 'range' ? { kind: 'range', lo: num(r.a), hi: num(r.b) } : { kind: r.from },
      to: r.to === 'value' ? { kind: 'value', value: num(r.v) } : { kind: r.to },
    })),
    // A label typed beside a new value becomes that value's label (the first label given for a value wins).
    value_labels: rules
      .filter((r) => r.to === 'value' && r.label.trim() && Number.isFinite(num(r.v) ?? NaN))
      .filter((r, i, all) => all.findIndex((x) => num(x.v) === num(r.v)) === i)
      .map((r) => ({ value: num(r.v), label: r.label.trim() })),
  };
  const set = (i: number, patch: Partial<RuleRow>) => setRules((rs) => rs.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  return (
    <Modal
      title="Recode"
      onClose={onClose}
      width={840}
      footer={
        <>
          {onPaste && (
            <button type="button" className="btn" disabled={!!problem} onClick={() => onPaste('recode', args)}>
              Paste
            </button>
          )}
          <Footer onClose={onClose} onRun={() => run('recode', args)} disabled={!!problem} running={running} action="Recode" />
        </>
      }
    >
      <Pick dataset={dataset} chosen={vars} onChange={setVars} numericOnly label="Numeric variables" />
      <div role="radiogroup" aria-label="Where the new values go">
        <label className="radio">
          <input type="radio" checked={intoNew} onChange={() => setIntoNew(true)} /> Into new variables (default): values no rule matches are left empty
        </label>
        <label className="radio">
          <input type="radio" checked={!intoNew} onChange={() => setIntoNew(false)} /> Into the same variables: values no rule matches stay as they are
        </label>
      </div>
      {intoNew && (
        <>
          <label className="fieldlabel" htmlFor="rNames">
            New names <span className="fieldhint">one per variable, in order, separated by commas</span>
          </label>
          <input id="rNames" className="textinput" value={names} onChange={(e) => setNames(e.target.value)} />
        </>
      )}
      <div className="fieldlabel">Rules, applied in order (the first that matches a value wins)</div>
      {rules.map((r, i) => (
        // Each part of a rule keeps its own width, so the arrows, new values and Remove buttons line up from row to row
        // whatever kind of old value a row has (PS-25).
        <div key={i} className="rulerow">
          <select aria-label={`Rule ${i + 1}: old`} value={r.from} onChange={(e) => set(i, { from: e.target.value as FromKind })}>
            <option value="value">Value</option>
            <option value="range">Range</option>
            <option value="missing">Missing</option>
            <option value="else">All other values</option>
          </select>
          <span className="ruleold">
            {r.from === 'value' && <input aria-label="Old value" className="textinput" style={{ width: 80 }} value={r.a} onChange={(e) => set(i, { a: e.target.value })} />}
            {r.from === 'range' && (
              <>
                <input aria-label="From (empty: lowest)" placeholder="lowest" className="textinput" style={{ width: 80 }} value={r.a} onChange={(e) => set(i, { a: e.target.value })} /> to
                <input aria-label="To (empty: highest)" placeholder="highest" className="textinput" style={{ width: 80 }} value={r.b} onChange={(e) => set(i, { b: e.target.value })} />
              </>
            )}
          </span>
          <span aria-hidden="true">→</span>
          <select aria-label={`Rule ${i + 1}: new`} value={r.to} onChange={(e) => set(i, { to: e.target.value as ToKind })}>
            <option value="value">Value</option>
            <option value="missing">Missing (empty)</option>
            <option value="copy">Same value</option>
          </select>
          <span className="rulenew">
            {r.to === 'value' && <input aria-label="New value" className="textinput" style={{ width: 80 }} value={r.v} onChange={(e) => set(i, { v: e.target.value })} />}
            {r.to === 'value' && <input aria-label={`Rule ${i + 1}: label of the new value (optional)`} placeholder="label (optional)" className="textinput" style={{ width: 120 }} value={r.label} onChange={(e) => set(i, { label: e.target.value })} />}
          </span>
          <button type="button" className="btn" aria-label={`Remove rule ${i + 1}`} disabled={rules.length === 1} onClick={() => setRules((rs) => rs.filter((_, j) => j !== i))}>
            Remove
          </button>
        </div>
      ))}
      <button type="button" className="btn" onClick={() => setRules((rs) => [...rs, { from: 'value', a: '', b: '', to: 'value', v: '', label: '' }])}>
        Add rule
      </button>
      {problem && <div className="fieldhint">{problem}</div>}
      {error && <div className="errbox" role="alert">{error}</div>}
    </Modal>
  );
}

export function ScaleDialog({ dataset, onClose, onDone, onPaste }: { dataset: DatasetInfo; onClose: () => void; onDone: Done; onPaste?: (command: string, args: unknown) => void }) {
  const [target, setTarget] = useState('');
  const [items, setItems] = useState<string[]>([]);
  const [reverse, setReverse] = useState<string[]>([]);
  const [method, setMethod] = useState<'mean' | 'sum' | 'prorated_sum'>('mean');
  const [lo, setLo] = useState('1');
  const [hi, setHi] = useState('5');
  const [minItems, setMinItems] = useState('');
  const { error, running, run } = useRun(onDone, onClose);
  // Items in the data's order, whatever order they were ticked in.
  const ordered = dataset.variables.map((v) => v.name).filter((n) => items.includes(n));
  const rev = ordered.filter((r) => reverse.includes(r));
  const args = {
    target: target.trim(),
    items: ordered,
    method,
    reverse: rev,
    scale_min: rev.length ? Number(lo) : null,
    scale_max: rev.length ? Number(hi) : null,
    min_items: minItems.trim() ? Number(minItems) : null,
  };
  const problem = !target.trim() ? 'Name the new variable.' : items.length < 2 ? 'Choose at least two items.' : rev.length && !(Number.isFinite(Number(lo)) && Number.isFinite(Number(hi))) ? 'Give the lowest and highest possible answers.' : null;
  return (
    <Modal
      title="Scale Score"
      onClose={onClose}
      width={640}
      footer={
        <>
          {onPaste && (
            <button type="button" className="btn" disabled={!!problem} onClick={() => onPaste('scale_score', args)}>
              Paste
            </button>
          )}
          <Footer onClose={onClose} onRun={() => run('scale_score', args)} disabled={!!problem} running={running} action="Score" />
        </>
      }
    >
      <label className="fieldlabel" htmlFor="sTarget">
        New variable
      </label>
      <input id="sTarget" className="textinput" autoFocus value={target} onChange={(e) => setTarget(e.target.value)} />
      <Pick dataset={dataset} chosen={items} onChange={setItems} numericOnly label="Items" />
      {items.length > 0 && (
        <fieldset style={{ border: 0, padding: 0 }}>
          <legend className="fieldlabel">Reverse-scored items</legend>
          {ordered.map((i) => (
            <label key={i} className="check" style={{ marginRight: 12 }}>
              <input type="checkbox" checked={reverse.includes(i)} onChange={(e) => setReverse((r) => (e.target.checked ? [...r, i] : r.filter((x) => x !== i)))} /> {i}
            </label>
          ))}
        </fieldset>
      )}
      {rev.length > 0 && (
        <div>
          Possible answers from <input aria-label="Lowest possible answer" className="textinput" style={{ width: 60 }} value={lo} onChange={(e) => setLo(e.target.value)} /> to{' '}
          <input aria-label="Highest possible answer" className="textinput" style={{ width: 60 }} value={hi} onChange={(e) => setHi(e.target.value)} />
          <span className="fieldhint"> a reversed answer becomes lowest + highest − answer</span>
        </div>
      )}
      <div role="radiogroup" aria-label="Score">
        <label className="radio">
          <input type="radio" checked={method === 'mean'} onChange={() => setMethod('mean')} /> Mean of the answered items (default)
        </label>
        <label className="radio">
          <input type="radio" checked={method === 'sum'} onChange={() => setMethod('sum')} /> Sum of the answered items
        </label>
        <label className="radio">
          <input type="radio" checked={method === 'prorated_sum'} onChange={() => setMethod('prorated_sum')} /> Prorated sum: the mean times the number of items
        </label>
      </div>
      <label className="fieldlabel" htmlFor="sMin">
        Fewest items answered <span className="fieldhint">empty: every item; fewer answered gives a missing score</span>
      </label>
      <input id="sMin" className="textinput" style={{ width: 80 }} value={minItems} onChange={(e) => setMinItems(e.target.value)} />
      {problem && <div className="fieldhint">{problem}</div>}
      {error && <div className="errbox" role="alert">{error}</div>}
    </Modal>
  );
}
