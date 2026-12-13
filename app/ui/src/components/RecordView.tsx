// The Record screen: the process record (TEACH-02 to TEACH-04). The student writes their question, why they chose each
// analysis, their review of its checks, their interpretation and a reflection; PrismStatistics's own steps are listed
// in between, marked as the program's. An instructor reviewing a copy (File › Open for Review) adds comments and checks
// that the numbers come out the same.

import { useEffect, useState } from 'react';
import { call } from '../bridge';
import type { OutputItem } from '../types';
import { KIND_WORDS, type RecordState } from '../record';
export { hiddenParagraphs, type RecordState } from '../record';
import { Icon } from './Icon';

const now = () => {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
};

interface Check {
  made_with: string;
  checked_with: string;
  results: { id: number; title: string; outcome: 'same' | 'differs' | 'failed' | 'not_compared'; detail: string }[];
}

export function RecordView({ results, review, record, onChanged, onExport }: { results: OutputItem[]; review: string | null; record: RecordState | null; onChanged: () => void; onExport: (format: 'docx' | 'html' | 'pdf') => void }) {
  const me: 'student' | 'instructor' = review ? 'instructor' : 'student';
  const kinds = review ? ['comment'] : ['question', 'prediction', 'reason', 'diagnostics', 'interpretation', 'reflection'];
  // Interpretation practice set by an instructor (TEACH-02): the passphrase that sets or changes it.
  const [pass, setPass] = useState('');
  const [practiceOpen, setPracticeOpen] = useState(false);
  const [kind, setKind] = useState(kinds[0]);
  const [about, setAbout] = useState<string>('');
  const [text, setText] = useState('');
  const [editing, setEditing] = useState<{ seq: number; text: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [check, setCheck] = useState<Check | null>(null);
  const [checking, setChecking] = useState(false);
  useEffect(() => setKind(kinds[0]), [review]); // eslint-disable-line react-hooks/exhaustive-deps

  const act = async (command: string, args: Record<string, unknown>) => {
    setError(null);
    try {
      await call(command, args);
      onChanged();
      return true;
    } catch (e) {
      setError((e as Error).message);
      return false;
    }
  };
  const add = async () => {
    if (await act('record_add', { kind, text, by: me, at: now(), result: about ? Number(about) : null })) setText('');
  };
  const reproduce = async () => {
    setChecking(true);
    try {
      setCheck(await call<Check>('reproduce', {}));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setChecking(false);
    }
  };
  const needsResult = kind === 'reason' || kind === 'diagnostics' || kind === 'interpretation';
  // The analysis plan (GUIDE-05), when one was recorded.
  type Plan = { plans: { seq: number; text: string; at: string | null; amended: boolean; reason: string | null; results_before: number }[]; results: { id: number; title: string; status: string; words: string }[] };
  const [plan, setPlan] = useState<Plan | null>(null);
  useEffect(() => {
    call<Plan>('plan_get').then(setPlan, () => setPlan(null));
  }, [record]);

  return (
    <div className="recordview">
      <h2>Process record</h2>
      <p className="fieldhint">
        Your work in order: what PrismStatistics did, and what you wrote about it, each marked. Write your question before you start, why you chose each analysis, what its checks tell you, your interpretation, and a reflection at the end. The record is saved in the project and can be exported. It records the work done here; it can’t show how you reasoned.
      </p>
      {review && (
        <div className="reviewbanner" role="note">
          <Icon name="info" />
          <span>
            <b>Review copy of {review}.</b> Your comments are marked as the instructor’s. Saving asks for a new name, so {review} stays as it was submitted.
          </span>
          <button type="button" className="btn" onClick={reproduce} disabled={checking}>
            {checking ? 'Checking…' : 'Check the numbers'}
          </button>
        </div>
      )}
      {check && (
        <section className="reproduce" aria-label="Whether the results reproduce">
          <h3>Running every analysis again</h3>
          <p className="fieldhint">
            Made with PrismStatistics {check.made_with}; checked with {check.checked_with}.
          </p>
          <ul>
            {check.results.map((r) => (
              <li key={r.id} className={r.outcome}>
                <b>{r.title}:</b> {r.outcome === 'same' ? 'the same numbers.' : r.detail}
              </li>
            ))}
          </ul>
        </section>
      )}
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
      {!review && (
        <label className="check">
          <input type="checkbox" checked={!!record?.hide_generated} disabled={!!record?.locked} onChange={(e) => act('record_settings', { hide_generated: e.target.checked })} /> Hide each template paragraph until its interpretation has been written here
          {record?.locked && <span className="fieldhint"> (set by your instructor)</span>}
        </label>
      )}
      <details className="practice" open={practiceOpen} onToggle={(e) => setPracticeOpen((e.target as HTMLDetailsElement).open)}>
        <summary>For instructors: interpretation practice</summary>
        <p className="fieldhint">
          Set practice on before handing the project out: each template paragraph stays hidden until the student has written their own interpretation of that result (and, if you ask, a prediction before running it). The numbers stay visible. Only your passphrase turns it off. The passphrase keeps it on in PrismStatistics; it isn’t a security control.
        </p>
        <span className="acknote">
          <input type="password" aria-label="Instructor passphrase" placeholder="Passphrase" value={pass} onChange={(e) => setPass(e.target.value)} autoComplete="off" />
          {record?.locked ? (
            <button type="button" className="btn" disabled={!pass} onClick={async () => (await act('record_settings', { hide_generated: false, unlock: pass })) && setPass('')}>
              Turn practice off
            </button>
          ) : (
            <button type="button" className="btn" disabled={pass.trim().length < 4} onClick={async () => (await act('record_settings', { hide_generated: true, lock: pass })) && setPass('')}>
              Set practice on, with this passphrase
            </button>
          )}
        </span>
      </details>

      {plan && plan.plans.length > 0 && (
        <section className="planview" aria-labelledby="planHead">
          <h3 id="planHead">Analysis plan</h3>
          {plan.plans.map((p) => (
            <div key={p.seq}>
              <p className="fieldhint">
                {p.amended ? `Amended${p.at ? ` ${p.at}` : ''}: ${p.reason ?? ''}` : `Recorded${p.at ? ` ${p.at}` : ''}, with ${p.results_before} result${p.results_before === 1 ? '' : 's'} in the output then.`}
              </p>
              <pre className="plantext">{p.text}</pre>
            </div>
          ))}
          <ul>
            {plan.results.map((r) => (
              <li key={r.id}>
                <b>{r.title}</b>: {r.words}
              </li>
            ))}
          </ul>
        </section>
      )}
      <ol className="recordlist">
        {(record?.entries ?? []).map((e) => (
          <li key={e.seq} className={`rec ${e.by}`}>
            <div className="rechead">
              <span className="who">{e.by === 'program' ? 'PrismStatistics' : e.by === 'instructor' ? 'Instructor' : 'Student'}</span>
              {e.kind !== 'step' && <span className="kind">{KIND_WORDS[e.kind] ?? e.kind}</span>}
              {e.result_title && <span className="about">about {e.result_title}</span>}
              {e.at && <span className="when">{e.at}</span>}
              {e.revised && <span className="when">revised</span>}
            </div>
            {editing?.seq === e.seq ? (
              <div className="recedit">
                <textarea className="textinput wide" rows={3} aria-label="Edit the entry" value={editing.text} onChange={(x) => setEditing({ seq: e.seq, text: x.target.value })} autoFocus />
                <button type="button" className="btn primary" onClick={async () => (await act('record_edit', { seq: e.seq, text: editing.text, by: me, at: now() })) && setEditing(null)}>
                  Save
                </button>
                <button type="button" className="btn" onClick={() => setEditing(null)}>
                  Cancel
                </button>
              </div>
            ) : e.kind === 'step' ? (
              <>
                <p>{e.results?.length ? e.results.map((r) => r.title).join('; ') : `${e.text}.`}</p>
                {typeof e.code === 'string' && e.code.trim() && (
                  <details className="reccode">
                    <summary>R code</summary>
                    <pre>{e.code}</pre>
                  </details>
                )}
              </>
            ) : e.kind === 'guidance' ? (
              <>
                <ul className="guidance">
                  {(e.answers ?? []).map((a, i) => (
                    <li key={i}>
                      {a.ask} <b>{a.answer}</b>
                    </li>
                  ))}
                </ul>
                <p>
                  It suggested {e.ending}. <span className="muted">(rules version {e.rules})</span>
                </p>
              </>
            ) : (
              <p className="said">{e.text}</p>
            )}
            {e.by === me && editing?.seq !== e.seq && (
              <div className="recactions">
                <button type="button" className="linkbtn" onClick={() => setEditing({ seq: e.seq, text: e.text })}>
                  Edit
                </button>
                <button type="button" className="linkbtn" onClick={() => act('record_delete', { seq: e.seq, by: me })}>
                  Delete
                </button>
              </div>
            )}
          </li>
        ))}
      </ol>

      <section className="recadd" aria-labelledby="recAddTitle">
        <h3 id="recAddTitle">{review ? 'Add a comment' : 'Add to the record'}</h3>
        {kinds.length > 1 && (
          <>
            <label className="fieldlabel" htmlFor="recKind">
              What you’re writing
            </label>
            <select id="recKind" value={kind} onChange={(e) => setKind(e.target.value)}>
              {kinds.map((k) => (
                <option key={k} value={k}>
                  {KIND_WORDS[k]}
                </option>
              ))}
            </select>
          </>
        )}
        <label className="fieldlabel" htmlFor="recAbout">
          About {needsResult && <span className="fieldhint">(choose the result)</span>}
        </label>
        <select id="recAbout" value={about} onChange={(e) => setAbout(e.target.value)}>
          <option value="">The project as a whole</option>
          {results.map((r) => (
            <option key={r.id} value={r.id}>
              {r.bundle.title}
            </option>
          ))}
        </select>
        <label className="fieldlabel" htmlFor="recText">
          {KIND_WORDS[kind]}
        </label>
        <textarea id="recText" className="textinput wide" rows={4} value={text} onChange={(e) => setText(e.target.value)} />
        <div className="recbuttons">
          <button type="button" className="btn primary" disabled={!text.trim() || (needsResult && !about)} onClick={add}>
            Add
          </button>
          <span style={{ flex: 1 }} />
          <span className="fieldhint">Export the record:</span>
          <button type="button" className="btn" onClick={() => onExport('docx')}>
            .docx
          </button>
          <button type="button" className="btn" onClick={() => onExport('html')}>
            HTML
          </button>
          <button type="button" className="btn" onClick={() => onExport('pdf')}>
            PDF
          </button>
        </div>
      </section>
    </div>
  );
}
