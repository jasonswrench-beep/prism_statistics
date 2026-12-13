// The Output tab: one card per result with its tables, diagnostics, method note, case accounting and the template
// APA paragraph. A failed result shows its reason and no interpretation (defaults table, row 16).

import { useEffect, useState } from 'react';
import { call } from '../bridge';
import { cellText, headingRuns, italicRuns, italicStats, plainText } from '../format';
import { chooseItemPath, download } from '../files';
import type { DiagnosticState, OutputItem, ResultTable } from '../types';
import { Icon } from './Icon';
import { Modal } from './Modal';
import { AiDraftBlock } from './AiWriter';
import { ExplainBlock } from './ExplainBlock';
import { CompareDialog } from './CompareDialog';
import { FamiliesCard, FamilyDialog, offersSensitivity, SensitivityButton, type Family } from './GuideParts';
import { BrushableChart, SelectionBar, type SelectionState } from './LinkedSelection';

const STATE: Record<DiagnosticState, { words: string; cls: string; icon: string }> = {
  no_concern_detected: { words: 'No concern detected', cls: 'ok', icon: 'check' },
  review_needed: { words: 'Review needed', cls: 'review', icon: 'warn' },
  unsupported_condition: { words: 'Unsupported condition', cls: 'stale', icon: 'warn' },
  not_assessed: { words: 'Not assessed', cls: 'na', icon: 'minus' },
};

function Italic({ text }: { text: string }) {
  return (
    <>
      {italicRuns(text).map((r, i) => (r.italic ? <i key={i}>{r.text}</i> : r.sub ? <sub key={i}>{r.text}</sub> : <span key={i}>{r.text}</span>))}
    </>
  );
}

/** Clicking an arrow of a path diagram (an element with data-param, such as "visual =~ x1" or "y ~ x") selects the
 *  table row of that parameter in the same result: by its name, as "x → y", or by its construct and indicator. */
function showParam(e: React.MouseEvent<HTMLDivElement>) {
  const g = (e.target as Element).closest('[data-param]');
  const result = (e.currentTarget as HTMLElement).closest('.tabpanel');
  if (!g || !result) return;
  const param = g.getAttribute('data-param') ?? '';
  const squash = (t: string | null) => (t ?? '').replace(/\s+/g, '');
  const m = /^(.+?)\s*(=~|<~|~~|~)\s*(.+)$/.exec(param);
  const wanted = new Set([squash(param)]);
  if (m && m[2] === '~') wanted.add(squash(`${m[3]} → ${m[1]}`));
  if (m && m[2] === '<~') wanted.add(squash(`${m[3]} → ${m[1]}`));
  for (const row of Array.from(result.querySelectorAll<HTMLTableRowElement>('table.apa tbody tr'))) {
    const c0 = squash(row.cells[0]?.textContent);
    const c1 = squash(row.cells[1]?.textContent);
    if (wanted.has(c0) || (m && (m[2] === '=~' || m[2] === '<~') && c0 === squash(m[1]) && c1 === squash(m[3]))) {
      result.querySelectorAll('tr.flash').forEach((r) => r.classList.remove('flash'));
      row.classList.add('flash');
      row.scrollIntoView({ block: 'center', behavior: 'smooth' });
      row.focus({ preventScroll: true });
      return;
    }
  }
}

/** The result just made, which gets the focus once it is drawn, so the keyboard lands on it after Run. */
let focusNext: number | null = null;
/** The analyses whose results can save values to the data, and what they save (PS-99). */
const SAVES: Record<string, string> = {
  regression: "Add the predicted values, residuals, standardized residuals, Cook's distances and leverages as new variables",
  count_regression: 'Add the predicted counts and the residuals as new variables',
  ordinal_regression: "Add each category's predicted probability and the most likely category as new variables",
  multinomial_regression: "Add each category's predicted probability and the most likely category as new variables",
  irt: "Add each case's trait score (EAP θ) and its standard error as new variables",
};

export function focusResult(items: OutputItem[]): void {
  focusNext = items[0]?.id ?? null;
}

export function OutputView({ items, onCopied, onChanged, onDataChanged, onExport, onEdit, aiReady, hidden, onRecord }: { items: OutputItem[]; onCopied: (msg: string) => void; onChanged: () => void; /** After a change to the data itself (new variables): loads the dataset again too. */ onDataChanged?: () => Promise<void>; onExport: (format: 'docx' | 'html' | 'pdf' | 'r') => void; onEdit?: (item: OutputItem) => void; aiReady: boolean; hidden?: Set<number>; onRecord?: () => void }) {
  const [current, setCurrent] = useState<number | null>(null);
  // Linked selection: cases brushed in a scatterplot, drawn in every chart that can show them.
  const [selection, setSelection] = useState<SelectionState | null>(null);
  const linked = (id: number, index: number) => (selection?.count ? selection.charts.find((c) => c.id === id && c.index === index) : undefined);
  useEffect(() => {
    if (!selection?.count) return;
    call<SelectionState>('selection_get', {}).then((s) => setSelection(s.count ? s : null), () => setSelection(null));
    // Only when the results change: the selection is redrawn for new charts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items]);
  const clearSelection = async () => {
    await call('selection_clear', {}).catch(() => undefined);
    setSelection(null);
  };
  // Output › Compare versions: the result being compared.
  const [comparing, setComparing] = useState<OutputItem | null>(null);
  // R code to read before Run again runs it: it may have come in a project someone sent.
  const [rCode, setRCode] = useState<{ id: number; code: string; title: string } | null>(null);
  const runAgain = async (id: number) => {
    const r = await call<{ code: string; title: string } | null>('rerun_r_code', { id });
    if (r) return setRCode({ id, ...r });
    await call('rerun', { id });
    onChanged();
  };
  // Testing families (GUIDE-04), and the result being added to one.
  const [families, setFamilies] = useState<Family[]>([]);
  const [familyFor, setFamilyFor] = useState<OutputItem | null>(null);
  useEffect(() => {
    call<Family[]>('families').then(setFamilies, () => setFamilies([]));
  }, [items]);
  /** Output › Duplicate: a copy of the result, so its settings can change while the original stays. */
  const duplicate = async (it: OutputItem) => {
    try {
      const r = await call<{ ids: number[] }>('duplicate_result', { id: it.id });
      focusNext = r.ids[0] ?? null;
      onCopied(`Duplicated as result ${r.ids.join(', ')}. Open its Settings… to change it; the original stays as it is.`);
      onChanged();
    } catch (e) {
      onCopied((e as Error).message);
    }
  };
  useEffect(() => {
    if (focusNext === null) return;
    const heading = document.getElementById(`rt-${focusNext}`);
    if (!heading) return;
    focusNext = null;
    heading.setAttribute('tabindex', '-1');
    heading.scrollIntoView({ block: 'start' });
    heading.focus({ preventScroll: true });
  });
  const [sample, setSample] = useState<string | null>(null);
  const [sampleError, setSampleError] = useState<string | null>(null);
  /** One figure (PNG, SVG) or table (CSV) on its own. */
  const saveItem = async (id: number, result: string, item: string, title: string, format: 'png' | 'svg' | 'csv') => {
    try {
      const path = await chooseItemPath(format, `${result} - ${title}`);
      if (path === null) return;
      if (path === undefined) {
        const r = await call<{ file_name: string; base64: string }>('export_item', { id, item, format });
        download(r.file_name, r.base64, format === 'png' ? 'image/png' : format === 'svg' ? 'image/svg+xml' : 'text/csv');
        onCopied(`Saved ${r.file_name}.`);
      } else {
        await call('export_item', { id, item, format, path });
        onCopied(`Saved ${path}.`);
      }
    } catch (e) {
      onCopied((e as Error).message);
    }
  };
  /** A table as tab-separated text, as shown, for pasting into a spreadsheet or document. */
  const copyTable = (t: ResultTable) => {
    const lines = [t.title, t.columns.join('\t'), ...t.rows.map((r) => r.map(cellText).join('\t')), ...(t.footnotes.length ? [`Note. ${t.footnotes.join(' ')}`] : [])];
    navigator.clipboard.writeText(lines.join('\n')).then(
      () => onCopied(`Copied the ${t.title} table. Paste it into a spreadsheet or a document.`),
      () => onCopied('The table could not be copied: the clipboard refused it.'),
    );
  };
  if (!items.length) {
    return (
      <div className="empty-state">
        <Icon name="output" />
        <h2>No output yet</h2>
        <p className="muted">Run an analysis from the Analyze menu. Its tables, checks and a draft APA paragraph appear here.</p>
      </div>
    );
  }
  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(plainText(text));
      onCopied('Paragraph copied');
    } catch {
      onCopied('Copy failed: select the text and press Ctrl+C');
    }
  };
  const describable = items.filter((it) => it.bundle.status.state === 'ok' && (it.bundle.method_id === 'desc.frequencies' || it.bundle.method_id === 'desc.descriptives'));
  const describe = async () => {
    // Every Frequencies result and the latest Descriptives result, in the order they were run.
    const latestDesc = [...describable].reverse().find((it) => it.bundle.method_id === 'desc.descriptives');
    const ids = describable.filter((it) => it.bundle.method_id === 'desc.frequencies' || it === latestDesc).map((it) => it.id);
    try {
      setSampleError(null);
      setSample((await call<{ paragraph: string }>('participants', { ids })).paragraph);
    } catch (e) {
      setSampleError((e as Error).message);
    }
  };
  return (
    <div className="outgrid">
      <nav className="card outline" aria-label="Output outline">
        <ul>
          {items.map((it) => (
            <li key={it.id}>
              <button
                type="button"
                aria-current={current === it.id}
                onClick={() => {
                  setCurrent(it.id);
                  document.getElementById(`result-${it.id}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
                }}
              >
                <Icon name="output" />
                {it.bundle.title}
              </button>
            </li>
          ))}
        </ul>
      </nav>
      <div style={{ display: 'grid', gap: 16, alignContent: 'start', minWidth: 0 }}>
        <div className="card" style={{ padding: 14, display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
          <button type="button" className="btn" onClick={() => onExport('docx')}>
            <Icon name="text" />
            Export as .docx
          </button>
          <button type="button" className="btn" onClick={() => onExport('html')}>
            <Icon name="output" />
            Export to HTML
          </button>
          <button type="button" className="btn" onClick={() => onExport('pdf')}>
            <Icon name="text" />
            Export to PDF
          </button>
          <button type="button" className="btn" onClick={() => onExport('r')} title="An R script that repeats these analyses in R">
            <Icon name="syntax" />
            R script
          </button>
          <span className="fieldhint">Every result below, with APA-style tables, checks, method notes and the template paragraphs. The PDF is tagged for screen readers (PDF/UA-1).</span>
        </div>
        <FamiliesCard families={families} onChanged={onChanged} />
        {describable.length > 0 && (
          <div className="card" style={{ padding: 14 }}>
            <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
              <button type="button" className="btn" onClick={describe}>
                <Icon name="users" />
                Describe the sample
              </button>
              <span className="fieldhint">Writes a participants paragraph from the Frequencies and Descriptives results above, using only the statistics you ran.</span>
            </div>
            {sampleError && <div className="errbox" role="alert" style={{ marginTop: 10 }}>{sampleError}</div>}
            {sample && (
              <div className="gen" style={{ marginTop: 12 }}>
                <div className="tag">
                  <Icon name="text" />
                  Template text · participants
                </div>
                <p className="para" style={{ margin: 0 }}>
                  <Italic text={sample} />
                </p>
                <div style={{ marginTop: 10 }}>
                  <button type="button" className="btn" onClick={() => copy(sample)}>
                    <Icon name="copy" />
                    Copy paragraph
                  </button>
                </div>
              </div>
            )}
          </div>
        )}
        {items.map((it) => {
          const b = it.bundle;
          const excluded = b.cases.total - b.cases.analyzed;
          return (
            <article className="card result" key={it.id} id={`result-${it.id}`} aria-labelledby={`rt-${it.id}`}>
              <div className="rhead">
                <h2 id={`rt-${it.id}`} tabIndex={-1}>{b.title}</h2>
                {b.status.state === 'failed' ? <span className="status stale">Not computed</span> : null}
                {it.command && it.command in SAVES && b.status.state === 'ok' && (
                  <button
                    type="button"
                    className="btn ghost editsettings"
                    title={SAVES[it.command]}
                    onClick={async () => {
                      try {
                        const r = await call<{ names: string[] }>('save_regression', { id: it.id });
                        // New variables: the data grid and the dialogs' variable lists load the dataset again.
                        await (onDataChanged ?? onChanged)();
                        onCopied(`Saved ${r.names.join(', ')} to the data.`);
                      } catch (e) {
                        onCopied((e as Error).message);
                      }
                    }}
                  >
                    Save values
                  </button>
                )}
                {onEdit && it.command && (
                  <button type="button" className="btn ghost editsettings" onClick={() => onEdit(it)} aria-label={`Open the settings of ${b.title} again`} title="Open this analysis's dialog with the same settings">
                    <Icon name="settings" />
                    Settings…
                  </button>
                )}
                {it.command && b.method_id !== 'power' && (
                  <>
                    <button type="button" className="btn ghost editsettings" onClick={() => duplicate(it)} aria-label={`Duplicate ${b.title}`} title="Keep a copy of this result, then change the copy's settings">
                      <Icon name="copy" />
                      Duplicate
                    </button>
                    {/* R's output is the code's own: no versions to compare, no checks to try remedies for, no p fields. */}
                    {b.method_id !== 'external.r' && (
                      <button type="button" className="btn ghost editsettings" onClick={() => setComparing(it)} aria-label={`Compare versions of ${b.title}`} title="Set this result beside another version of it, or beside a fresh run on the data as they are now">
                        Compare…
                      </button>
                    )}
                    {/* A simulation teaches what a test does: it has no remedies to try and no p value to adjust (PS-205). */}
                    {b.method_id !== 'external.r' && !b.method_id.startsWith('teaching.') && (
                      <>
                        {/* Remedies answer a flagged check; a family needs a p value. */}
                        {offersSensitivity(it.command, b.diagnostics) && <SensitivityButton item={it} onRan={onChanged} say={onCopied} />}
                        {Object.entries(b.fields).some(([k, v]) => typeof v === 'number' && (k === 'p' || k.endsWith('.p'))) && (
                          <button type="button" className="btn ghost editsettings" onClick={() => setFamilyFor(it)} title="Adjust this result's p values together with other results' (Holm and others)">
                            Family…
                          </button>
                        )}
                      </>
                    )}
                  </>
                )}
                {it.stale && (
                  <span className="ractions">
                    <span className="status review">
                      <Icon name="warn" />
                      Out of date
                    </span>
                    <button type="button" className="btn" onClick={() => runAgain(it.id)}>
                      <Icon name="refresh" />
                      Run again
                    </button>
                  </span>
                )}
              </div>
              {it.stale && <div className="rmeta" style={{ color: 'var(--warn-ink)' }}>Running this analysis again now gives different numbers: the data changed after it was run (for example a new missing-value code), or a newer version of PrismStatistics computes it differently (the changelog says which). Run it again to update.{it.made_from ? ` It was made from ${it.made_from}; the Record screen’s Check the numbers checks it against those data.` : ''}</div>}
              {(it.notes ?? []).map((n) => (
                <div key={n} className="rmeta guidenote">
                  <Italic text={n} />
                </div>
              ))}
              <div className="rmeta">
                {b.method_id === 'power' ? 'Planning: no data used.' : b.method_id === 'teaching.simulation' ? 'Simulation: no data used.' : b.method_id === 'doe.design' ? 'A design to run: no data used yet.' : b.method_id === 'external.r' ? `R had a copy of all ${b.cases.total} cases; how many it used is up to the code (print nrow() of what it analyzed to show it).` : `${b.cases.analyzed} of ${b.cases.total} cases analyzed${b.cases.by_variable ? ', each variable on its own valid values (its N is in the table)' : ''}`}
                {excluded > 0 && b.cases.excluded.length > 0 && <> · excluded: {b.cases.excluded.map((e) => `${e.reason} (${e.count})`).join(', ')}</>}
              </div>
              <div className="tabpanel">
                {b.status.state === 'failed' && (
                  <div className="callout warn" role="alert" style={{ marginBottom: 14 }}>
                    <Icon name="warn" />
                    <div>
                      <b>No result to interpret.</b> {b.status.reason}
                    </div>
                  </div>
                )}
                {(b.charts ?? []).map((c, ci) => (
                  // The SVG is drawn by the engine from numbers and escaped labels; it carries role="img" and its alt text.
                  <figure className="chartfig" key={c.id}>
                    <figcaption>{c.title}</figcaption>
                    {it.command === 'chart' && c.id === 'scatter' ? (
                      <BrushableChart id={it.id} svg={linked(it.id, ci)?.svg ?? c.svg} onSelected={(s) => setSelection(s.count ? s : null)} />
                    ) : (
                      <div className="chartsvg" dangerouslySetInnerHTML={{ __html: linked(it.id, ci)?.svg ?? c.svg }} onClick={showParam} />
                    )}
                    {linked(it.id, ci)?.said && <p className="fieldhint">{linked(it.id, ci)?.said}</p>}
                    <div className="itemtools">
                      <button type="button" className="btn ghost" onClick={() => saveItem(it.id, b.title, c.id, c.title, 'png')} aria-label={`Save ${c.title} as a PNG image`}>
                        Save PNG
                      </button>
                      <button type="button" className="btn ghost" onClick={() => saveItem(it.id, b.title, c.id, c.title, 'svg')} aria-label={`Save ${c.title} as an SVG image`}>
                        Save SVG
                      </button>
                    </div>
                  </figure>
                ))}
                {b.tables.map((t) => {
                  // A column of sentences (quotes, reasons) reads left-aligned, header and all (PS-180).
                  const prose = new Set(t.columns.map((_, j) => j).filter((j) => j > 0 && t.rows.some((r) => r[j]?.kind === 'text' && cellText(r[j]).length > 24)));
                  return (
                  <div key={t.id} style={{ overflowX: 'auto' }}>
                    <table className={t.id === 'console' ? 'apa console' : 'apa'}>
                      <caption>{t.title}</caption>
                      <thead>
                        <tr>
                          {t.columns.map((c, j) => (
                            <th key={c} scope="col" className={prose.has(j) ? 'left' : undefined}>
                              {headingRuns(c).map((r, i) => (r.italic ? <i key={i}>{r.text}</i> : <span key={i}>{r.text}</span>))}
                            </th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {t.rows.map((r, i) => (
                          <tr key={i} tabIndex={-1}>
                            {r.map((c, j) => (
                              <td key={j} className={[c.kind === 'text' ? (cellText(c).length <= 10 ? 'txt short' : 'txt') : '', prose.has(j) ? 'left' : ''].filter(Boolean).join(' ') || undefined}>{cellText(c)}</td>
                            ))}
                          </tr>
                        ))}
                      </tbody>
                    </table>
                    {t.footnotes.length > 0 && <p className="tnote">Note. {t.footnotes.join(' ')}</p>}
                    <div className="itemtools">
                      <button type="button" className="btn ghost" onClick={() => copyTable(t)} aria-label={`Copy the ${t.title} table`}>
                        Copy table
                      </button>
                      <button type="button" className="btn ghost" onClick={() => saveItem(it.id, b.title, t.id, t.title, 'csv')} aria-label={`Save the ${t.title} table as CSV`}>
                        Save CSV
                      </button>
                    </div>
                  </div>
                  );
                })}
                {b.diagnostics.length > 0 && (
                  <>
                    <h3 style={{ margin: '8px 0' }}>Checks</h3>
                    <div className="diaglist">
                      {b.diagnostics.map((d) => (
                        <div className="diag" key={d.id}>
                          <b>{d.title}</b>
                          <span className={`status ${STATE[d.state].cls}`}>
                            <Icon name={STATE[d.state].icon} />
                            {STATE[d.state].words}
                          </span>
                          {/* Statistical symbols in a check's text are italic, as in the tables (PS-59). */}
                          <p>
                            <Italic text={italicStats(d.message)} />
                          </p>
                        </div>
                      ))}
                    </div>
                  </>
                )}
                <ExplainBlock item={it} />
                {it.paragraph && hidden?.has(it.id) && (
                  <div className="gen" style={{ marginTop: 16 }}>
                    <div className="tag">
                      <Icon name="text" />
                      Template text · hidden until you write your own
                    </div>
                    <p style={{ margin: 0 }}>
                      Write your interpretation of this result on the Record screen first; the template paragraph appears here once you have.{' '}
                      {onRecord && (
                        <button type="button" className="linkbtn" onClick={onRecord}>
                          Go to the Record screen
                        </button>
                      )}
                    </p>
                  </div>
                )}
                {it.paragraph && !hidden?.has(it.id) && (
                  <div className="gen" style={{ marginTop: 16 }}>
                    <div className="tag">
                      <Icon name="text" />
                      Template text · numbers bound to this result
                    </div>
                    <p className="para" style={{ margin: 0 }}>
                      <Italic text={it.paragraph} />
                    </p>
                    <div style={{ marginTop: 10 }}>
                      <button type="button" className="btn" onClick={() => copy(it.paragraph!)}>
                        <Icon name="copy" />
                        Copy paragraph
                      </button>
                    </div>
                  </div>
                )}
                <AiDraftBlock item={it} ready={aiReady} onChanged={onChanged} onCopied={onCopied} />
                <p className="tnote" style={{ marginTop: 14 }}>
                  <b>Method.</b> {b.method_note}
                </p>
              </div>
            </article>
          );
        })}
      </div>
      {comparing && <CompareDialog item={comparing} items={items} onClose={() => setComparing(null)} />}
      {selection && selection.count > 0 && <SelectionBar sel={selection} onClear={clearSelection} onSaved={async (m) => (await (onDataChanged ?? onChanged)(), onCopied(m))} />}
      {rCode && (
        <Modal
          title="Run this R code again?"
          onClose={() => setRCode(null)}
          width={760}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setRCode(null)}>
                Cancel
              </button>
              <button type="button" className="btn primary" onClick={async () => { const id = rCode.id; setRCode(null); await call('rerun', { id, r_code_confirmed: true }); onChanged(); }}>
                Run in R
              </button>
            </>
          }
        >
          <p className="fieldhint" style={{ marginTop: 0 }}>
            This result{rCode.title ? ` (${rCode.title})` : ''} was made by R code, which runs in R on this computer with your rights. If the project came from someone else, read the code first: R code can change or delete files.
          </p>
          <pre className="rcode" style={{ maxHeight: 360, overflow: 'auto', whiteSpace: 'pre', fontFamily: 'var(--mono, monospace)' }}>{rCode.code}</pre>
        </Modal>
      )}
      {familyFor && <FamilyDialog item={familyFor} families={families} onClose={() => setFamilyFor(null)} onSaved={() => (setFamilyFor(null), onChanged())} />}
    </div>
  );
}
