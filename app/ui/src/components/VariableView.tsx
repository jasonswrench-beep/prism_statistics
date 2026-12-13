// Variable View: name, type, label, value labels, missing codes and measure for each variable (FAM-03).

import { useState } from 'react';
import { call } from '../bridge';
import { parseCodes, parseValueLabels } from '../format';
import { ROLES, type DatasetInfo, type Measure, type VariableInfo } from '../types';
import { Icon, MeasureMark } from './Icon';
import { AddVariableDialog } from './DataView';

export function VariableView({ dataset, onChange }: { dataset: DatasetInfo; onChange: (d: DatasetInfo) => void }) {
  const [editing, setEditing] = useState<VariableInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  // A delete asks once more on the same button, so one stray click deletes nothing (Edit › Undo also restores it).
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);

  const update = async (name: string, patch: Record<string, unknown>) => {
    try {
      setError(null);
      onChange(await call<DatasetInfo>('update_variable', { name, ...patch }));
    } catch (e) {
      setError((e as Error).message);
    }
  };

  // Rename, delete and change type (PS-10): each returns the dataset with a report.
  const edit = async (command: string, args: Record<string, unknown>, done?: (report: unknown) => string | null) => {
    try {
      setError(null);
      setNote(null);
      const r = await call<{ report: unknown; dataset: DatasetInfo }>(command, args);
      onChange(r.dataset);
      setNote(done ? done(r.report) : null);
      return true;
    } catch (e) {
      setError((e as Error).message);
      return false;
    }
  };

  return (
    <div className="gridwrap">
      <div className="gridbar">
        <button type="button" className="btn" onClick={() => setAdding(true)}>
          Add variable…
        </button>
      </div>
      {adding && (
        <AddVariableDialog
          taken={dataset.variables.map((v) => v.name)}
          onClose={() => setAdding(false)}
          onAdd={async (name, text, label) => {
            onChange(await call<DatasetInfo>('add_variable', { name, text, label: label || null }));
            setAdding(false);
          }}
        />
      )}
      {error && <div className="errbox" role="alert">{error}</div>}
      {note && <div className="fieldhint" role="status" style={{ padding: '4px 8px' }}>{note}</div>}
      <div className="gridscroll">
        <table className="dg vv" aria-label="Variable View">
          <thead>
            <tr>
              <th className="rn" scope="col">
                #
              </th>
              <th className="id" scope="col">Name</th>
              <th scope="col">Type</th>
              <th scope="col">Label</th>
              <th scope="col">Values</th>
              <th scope="col">
                Missing
                <small id="missingHint"> codes, separated by commas</small>
              </th>
              <th scope="col">Measure</th>
              <th scope="col">
                Role
                <small> a hint for dialogs</small>
              </th>
              <th scope="col">Units</th>
              <th scope="col">Notes</th>
              <th scope="col">Empty cells</th>
              <th scope="col">
                <span className="sr-only">Delete</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {dataset.variables.map((v, i) => (
              <tr key={v.id}>
                <th className="rn" scope="row">
                  {i + 1}
                </th>
                <td className="id">
                  <input
                    aria-label={`Name of ${v.name}`}
                    style={{ width: 120 }}
                    defaultValue={v.name}
                    key={`${v.id}-name-${v.name}`}
                    onBlur={async (e) => {
                      const to = e.target.value.trim();
                      const input = e.target;
                      if (to === v.name) return;
                      if (!(await edit('rename_variable', { name: v.name, to }))) input.value = v.name;
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
                      if (e.key === 'Escape') {
                        (e.target as HTMLInputElement).value = v.name;
                        (e.target as HTMLInputElement).blur();
                      }
                    }}
                  />
                </td>
                <td>
                  <select
                    aria-label={`Type of ${v.name}`}
                    value={v.date ? 'date' : v.type}
                    onChange={(e) =>
                      edit('change_type', { name: v.name, value_type: e.target.value }, (r) => {
                        const rep = r as { converted: number; unreadable: number; example?: string | null };
                        return e.target.value === 'numeric'
                          ? `${v.name} is numeric: ${rep.converted} values read as numbers${rep.unreadable ? `; ${rep.unreadable} could not be read (such as "${rep.example}") and are now empty` : ''}. Edit › Undo puts it back.`
                          : `${v.name} is text now; its value labels and missing codes were removed. Edit › Undo puts them back.`;
                      })
                    }
                  >
                    {v.date && <option value="date" disabled>{{ date: 'Date', date_time: 'Date and time', time: 'Time' }[v.date]}</option>}
                    <option value="numeric">Numeric</option>
                    <option value="text">Text</option>
                  </select>
                </td>
                <td style={{ minWidth: 180 }}>
                  <input aria-label={`Label for ${v.name}`} defaultValue={v.label} key={`${v.id}-${v.label}`} onBlur={(e) => e.target.value !== v.label && update(v.name, { label: e.target.value })} onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()} />
                </td>
                <td>
                  <button type="button" className="tb vlabels" disabled={v.type !== 'numeric' || !!v.date} onClick={() => setEditing(v)} aria-label={`Value labels for ${v.name}`} title={v.value_labels.map((l) => `${l.value} = ${l.label}`).join(', ') || undefined}>
                    {v.value_labels.length ? v.value_labels.slice(0, 2).map((l) => `${l.value} = ${l.label}`).join(', ') + (v.value_labels.length > 2 ? ', …' : '') : 'None'}
                  </button>
                </td>
                <td className="missing">
                  <div className="misscell">
                  <input
                    aria-label={`Missing-value codes for ${v.name}`}
                    placeholder="None (e.g. -9, 99)"
                    title="One or more codes, separated by commas, such as -9, 99"
                    aria-describedby="missingHint"
                    disabled={v.type !== 'numeric' || !!v.date}
                    defaultValue={v.missing_values.join(', ')}
                    key={`${v.id}-${v.missing_values.join(',')}`}
                    onBlur={(e) => {
                      const { codes, error: err } = parseCodes(e.target.value);
                      if (err) return setError(`${v.name}: ${err}`);
                      if (codes.join(',') !== v.missing_values.join(',')) update(v.name, { missing_values: codes });
                    }}
                    onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()}
                  />
                  {v.missing_ranges?.length ? <span className="fieldhint">{v.missing_values.length ? ' and ' : ''}{v.missing_ranges.map(([lo, hi]) => `${lo} to ${hi}`).join(', ')}</span> : null}
                  </div>
                </td>
                <td className="meas">
                  <span className="measure">
                    <MeasureMark v={v} />
                    <select aria-label={`Measure for ${v.name}`} value={v.measure} onChange={(e) => update(v.name, { measure: e.target.value as Measure })}>
                      <option value="nominal">Nominal</option>
                      <option value="ordinal">Ordinal</option>
                      <option value="scale" disabled={v.type !== 'numeric'}>
                        Scale
                      </option>
                    </select>
                  </span>
                </td>
                <td>
                  <select aria-label={`Role for ${v.name}`} value={v.role ?? ''} onChange={(e) => update(v.name, { role: e.target.value })}>
                    <option value="">None</option>
                    {ROLES.map(([r, w]) => (
                      <option key={r} value={r}>
                        {w}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <input aria-label={`Units for ${v.name}`} placeholder="e.g. cm" style={{ width: 90 }} defaultValue={v.units ?? ''} key={`${v.id}-u-${v.units ?? ''}`} onBlur={(e) => e.target.value.trim() !== (v.units ?? '') && update(v.name, { units: e.target.value })} onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()} />
                </td>
                <td style={{ minWidth: 160 }}>
                  <input aria-label={`Notes for ${v.name}`} title={v.notes || undefined} defaultValue={v.notes ?? ''} key={`${v.id}-n-${v.notes ?? ''}`} onBlur={(e) => e.target.value.trim() !== (v.notes ?? '') && update(v.name, { notes: e.target.value })} onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()} />
                </td>
                <td className="num">{v.empty}</td>
                <td>
                  <button
                    type="button"
                    className="tb"
                    aria-label={confirmDelete === v.name ? `Confirm: delete ${v.name}` : `Delete ${v.name}`}
                    onBlur={() => setConfirmDelete((c) => (c === v.name ? null : c))}
                    onClick={() => {
                      if (confirmDelete !== v.name) return setConfirmDelete(v.name);
                      setConfirmDelete(null);
                      edit('delete_variables', { names: [v.name] }, () => `${v.name} was deleted. Edit › Undo brings it back.`);
                    }}
                  >
                    {confirmDelete === v.name ? 'Delete?' : 'Delete'}
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {editing && <ValueLabelsDialog variable={editing} onClose={() => setEditing(null)} onSave={(labels) => (update(editing.name, { value_labels: labels }), setEditing(null))} />}
    </div>
  );
}

function ValueLabelsDialog({ variable, onClose, onSave }: { variable: VariableInfo; onClose: () => void; onSave: (l: { value: number; label: string }[]) => void }) {
  const [text, setText] = useState(variable.value_labels.map((l) => `${l.value} = ${l.label}`).join('\n'));
  const [error, setError] = useState<string | null>(null);
  const save = () => {
    const r = parseValueLabels(text);
    if (r.error) return setError(r.error);
    onSave(r.labels);
  };
  return (
    <div className="overlay open" onKeyDown={(e) => e.key === 'Escape' && onClose()}>
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby="vlTitle" style={{ width: 'min(480px,100%)' }}>
        <header>
          <h2 id="vlTitle">Value labels: {variable.name}</h2>
          <button type="button" className="iconbtn x" aria-label="Close" onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <div className="dbody vlabels">
          <label className="fieldlabel" htmlFor="vlText">
            One per line, code first <span className="fieldhint">for example 1 = Urban</span>
          </label>
          <textarea id="vlText" autoFocus value={text} onChange={(e) => setText(e.target.value)} />
          {error && (
            <div className="inline-err" role="alert">
              <Icon name="warn" />
              {error}
            </div>
          )}
          <p className="fieldhint">Labels are stored by code, so changing a label never changes which cases an analysis uses.</p>
        </div>
        <footer>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" onClick={save}>
            Save labels
          </button>
        </footer>
      </div>
    </div>
  );
}
