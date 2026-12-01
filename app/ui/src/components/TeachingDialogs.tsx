// Tools › Teaching (TEACH-05, T6-11): simulations of sampling, intervals and power; practice data from a template and a
// seed; and an instructor's assignment (instructions, the procedures it allows, questions checked against a key within
// a tolerance), which a student answers in the project.

import { useEffect, useState } from 'react';
import { ANALYSES } from '../analyses';
import { call } from '../bridge';
import type { DatasetInfo, OutputItem, ProjectState } from '../types';
import { Modal } from './Modal';

type Kind = 'sampling' | 'coverage' | 'power';

export function SimulationDialog({ onClose, onDone, onPaste }: { onClose: () => void; onDone: (items: OutputItem[]) => void; onPaste?: (command: string, args: unknown) => void }) {
  const [kind, setKind] = useState<Kind>('sampling');
  const [population, setPopulation] = useState('normal');
  const [f, setF] = useState<Record<string, string>>({ mean: '100', sd: '15', n: '30', reps: '1000', level: '0.95', effect: '0.5', alpha: '0.05', seed: '2027' });
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const field = (k: string, label: string, hint?: string) => (
    <label className="field">
      <span>{label}</span>
      <input inputMode="decimal" value={f[k]} onChange={(e) => setF({ ...f, [k]: e.target.value })} style={{ width: 90 }} />
      {hint && <span className="fieldhint">{hint}</span>}
    </label>
  );
  const binary = population === 'binary';
  const args = () => {
    const a: Record<string, unknown> = { kind, population, mean: Number(f.mean), n: Number(f.n), reps: Number(f.reps), seed: Number(f.seed) };
    if (!binary) a.sd = Number(f.sd);
    if (kind === 'coverage') a.level = Number(f.level);
    if (kind === 'power') Object.assign(a, { effect: Number(f.effect), alpha: Number(f.alpha) });
    return a;
  };
  const run = async () => {
    setRunning(true);
    setError(null);
    try {
      onDone(await call<OutputItem[]>('simulation', args()));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setRunning(false);
    }
  };
  return (
    <Modal
      title="Simulations"
      onClose={onClose}
      width={560}
      footer={
        <>
          {onPaste && (
            <button type="button" className="btn" onClick={() => onPaste('simulation', args())}>
              Paste
            </button>
          )}
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" disabled={running} onClick={run}>
            {running ? 'Simulating…' : 'Simulate'}
          </button>
        </>
      }
    >
      <p className="fieldhint" style={{ marginTop: 0 }}>
        Draws samples again and again from a population you describe, with a seed, so the class can see the same result. Needs no data.
      </p>
      <fieldset>
        <legend>What to see</legend>
        {(
          [
            ['sampling', 'The sampling distribution of the mean (the central limit theorem)'],
            ['coverage', 'How often confidence intervals cover the true mean'],
            ['power', 'How often a two-group t test finds an effect (power)'],
          ] as [Kind, string][]
        ).map(([k, label]) => (
          <label key={k} className="radio">
            <input type="radio" name="simkind" checked={kind === k} onChange={() => setKind(k)} />
            {label}
          </label>
        ))}
      </fieldset>
      <div className="importopts">
        <label className="field">
          <span>Population</span>
          <select value={population} onChange={(e) => setPopulation(e.target.value)}>
            <option value="normal">Normal</option>
            <option value="skewed">Right-skewed</option>
            <option value="uniform">Uniform</option>
            <option value="binary">0/1 (yes or no)</option>
          </select>
        </label>
        {field('mean', binary ? 'Proportion of 1s' : 'Mean')}
        {!binary && field('sd', 'SD')}
        {field('n', kind === 'power' ? 'Sample size per group' : 'Sample size')}
        {field('reps', 'Repetitions')}
        {kind === 'coverage' && field('level', 'Confidence level')}
        {kind === 'power' && field('effect', 'Effect (d)', 'the difference in SDs')}
        {kind === 'power' && field('alpha', 'Alpha')}
        {field('seed', 'Seed')}
      </div>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}

type Template = 'two_groups' | 'paired' | 'correlation' | 'groups';
const TEMPLATES: { value: Template; label: string; effect: string }[] = [
  { value: 'two_groups', label: 'Two groups (an independent-samples t test)', effect: 'Difference between the groups, in SDs' },
  { value: 'paired', label: 'Before and after (a paired t test)', effect: 'Change from before to after, in SDs' },
  { value: 'correlation', label: 'A relationship (correlation and regression)', effect: 'Correlation' },
  { value: 'groups', label: 'Several groups (one-way ANOVA)', effect: 'Difference between neighbouring groups, in SDs' },
];

export interface PracticeSpec {
  template: Template;
  n: number;
  effect: number;
  groups?: number;
  seed?: number;
}

function PracticeFields({ spec, onChange }: { spec: PracticeSpec; onChange: (s: PracticeSpec) => void }) {
  const t = TEMPLATES.find((x) => x.value === spec.template) ?? TEMPLATES[0];
  return (
    <>
      <label className="field">
        <span>Template</span>
        <select value={spec.template} onChange={(e) => onChange({ ...spec, template: e.target.value as Template, effect: e.target.value === 'correlation' ? 0.4 : 0.5 })}>
          {TEMPLATES.map((x) => (
            <option key={x.value} value={x.value}>
              {x.label}
            </option>
          ))}
        </select>
      </label>
      <div className="importopts">
        <label className="field">
          <span>{spec.template === 'two_groups' || spec.template === 'groups' ? 'Cases per group' : 'Cases'}</span>
          <input inputMode="numeric" value={String(spec.n)} onChange={(e) => onChange({ ...spec, n: Number(e.target.value) })} style={{ width: 80 }} />
        </label>
        <label className="field">
          <span>{t.effect}</span>
          <input inputMode="decimal" value={String(spec.effect)} onChange={(e) => onChange({ ...spec, effect: Number(e.target.value) })} style={{ width: 80 }} />
        </label>
        {spec.template === 'groups' && (
          <label className="field">
            <span>Groups</span>
            <input inputMode="numeric" value={String(spec.groups ?? 3)} onChange={(e) => onChange({ ...spec, groups: Number(e.target.value) })} style={{ width: 60 }} />
          </label>
        )}
      </div>
    </>
  );
}

type Opened = { dataset: DatasetInfo; state: ProjectState; cases: number; seed: number };

export function PracticeDialog({ fromAssignment, onClose, onDone }: { fromAssignment: boolean; onClose: () => void; onDone: (r: Opened) => void }) {
  const [spec, setSpec] = useState<PracticeSpec>({ template: 'two_groups', n: 30, effect: 0.5 });
  const [seed, setSeed] = useState('');
  const [student, setStudent] = useState('');
  const [error, setError] = useState<string | null>(null);
  const run = async () => {
    setError(null);
    try {
      const args: Record<string, unknown> = { student: student.trim() || null };
      if (!fromAssignment) args.spec = spec;
      if (seed.trim()) args.seed = Number(seed);
      onDone(await call<Opened>('practice_data', args));
    } catch (e) {
      setError((e as Error).message);
    }
  };
  return (
    <Modal
      title="Practice Data"
      onClose={onClose}
      width={560}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" disabled={fromAssignment && !student.trim()} onClick={run}>
            Make the data
          </button>
        </>
      }
    >
      <p className="fieldhint" style={{ marginTop: 0 }}>
        {fromAssignment
          ? 'The assignment sets the practice data. Your name or ID gives you your own data, and the same name always gives the same data. The open data are offered for saving first.'
          : 'Opens new data drawn from a template. The same seed (and name, when given) always gives the same data; a name gives each student their own. The open data are offered for saving first.'}
      </p>
      {!fromAssignment && <PracticeFields spec={spec} onChange={setSpec} />}
      <div className="importopts">
        <label className="field">
          <span>Your name or student ID{fromAssignment ? '' : ' (optional)'}</span>
          <input value={student} onChange={(e) => setStudent(e.target.value)} style={{ width: 220 }} autoFocus />
        </label>
        {!fromAssignment && (
          <label className="field">
            <span>Seed (empty: a new one)</span>
            <input inputMode="numeric" value={seed} onChange={(e) => setSeed(e.target.value)} style={{ width: 110 }} />
          </label>
        )}
      </div>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}

interface Question {
  id: string;
  prompt: string;
  answer?: number | null;
  from?: { command: string; args: unknown; field: string } | null;
  tolerance: number;
  relative?: boolean;
  given?: number | null;
  correct?: boolean | null;
  tries?: number;
}

interface Assignment {
  title: string;
  instructions: string;
  allowed: string[];
  questions: Question[];
  practice: PracticeSpec | boolean | null;
  locked: boolean;
  key_shown: boolean;
  set_with?: string | null;
  running?: string;
}

/** The analysis commands, by the name their dialog shows. */
function procedures(): { command: string; label: string }[] {
  const seen = new Map<string, string>();
  for (const d of Object.values(ANALYSES)) if (!seen.has(d.command)) seen.set(d.command, d.title);
  for (const [c, l] of [
    ['frequencies', 'Frequencies'],
    ['descriptives', 'Descriptives'],
    ['ttest_independent', 'Independent-Samples T Test'],
    ['power', 'Power Analysis'],
    ['simulation', 'Simulations'],
  ])
    if (!seen.has(c)) seen.set(c, l);
  return [...seen].map(([command, label]) => ({ command, label })).sort((a, b) => a.label.localeCompare(b.label));
}

/** A question's key as typed: a number, or a script line and a result value. */
type Draft = { id: string; prompt: string; key: string; line: string; field: string; tolerance: string; relative: boolean };

function toDraft(q: Question): Draft {
  return { id: q.id, prompt: q.prompt, key: q.answer == null ? '' : String(q.answer), line: q.from ? `${q.from.command} ${JSON.stringify(q.from.args)}` : '', field: q.from?.field ?? '', tolerance: String(q.tolerance ?? 0), relative: !!q.relative };
}

function fromDraft(d: Draft): Question {
  const q: Question = { id: d.id.trim(), prompt: d.prompt.trim(), tolerance: Number(d.tolerance) || 0, relative: d.relative };
  if (d.line.trim()) {
    const m = d.line.trim().match(/^(\w+)\s*(.*)$/);
    if (!m) throw new Error(`Question ${d.id}: write the analysis as a script line, such as descriptives {"variables": ["score"]}.`);
    let args: unknown = {};
    try {
      args = m[2] ? JSON.parse(m[2]) : {};
    } catch {
      throw new Error(`Question ${d.id}: the analysis settings aren't a script line's settings.`);
    }
    q.from = { command: m[1], args, field: d.field.trim() };
  } else q.answer = d.key.trim() === '' ? null : Number(d.key);
  return q;
}

export function AssignmentDialog({ onClose, onChanged, onPractice }: { onClose: () => void; onChanged: () => void; onPractice: () => void }) {
  const [a, setA] = useState<Assignment | null | undefined>(undefined);
  const [editing, setEditing] = useState(false);
  const [unlock, setUnlock] = useState('');
  const [answers, setAnswers] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  // The instructor's form.
  const [title, setTitle] = useState('');
  const [instructions, setInstructions] = useState('');
  const [allowed, setAllowed] = useState<string[]>([]);
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [practice, setPractice] = useState<PracticeSpec | null>(null);
  const [lock, setLock] = useState('');
  const load = async (pass?: string) => {
    const v = await call<{ assignment: Assignment | null }>('assignment_get', pass ? { unlock: pass } : {});
    setA(v.assignment);
    return v.assignment;
  };
  useEffect(() => {
    load().catch((e) => setError((e as Error).message));
  }, []);
  const edit = async () => {
    setError(null);
    const v = a ? await load(unlock || undefined) : null;
    if (v && !v.key_shown) {
      setError('The instructor locked this assignment. Type their passphrase to change it.');
      return;
    }
    setTitle(v?.title ?? '');
    setInstructions(v?.instructions ?? '');
    setAllowed(v?.allowed ?? []);
    setDrafts((v?.questions ?? []).map(toDraft));
    setPractice(v && typeof v.practice === 'object' ? v.practice : null);
    setEditing(true);
  };
  const save = async (clear = false) => {
    setError(null);
    try {
      const questions = drafts.map(fromDraft);
      await call('assignment_set', clear ? { title: '', clear: true, unlock: unlock || null } : { title, instructions, allowed, questions, practice, lock: lock || null, unlock: unlock || null });
      setEditing(false);
      setLock('');
      await load();
      onChanged();
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const check = async (q: Question) => {
    setError(null);
    setSaid(null);
    try {
      const v = await call<{ correct: boolean; assignment: { assignment: Assignment } }>('assignment_answer', { question: q.id, value: Number(answers[q.id]) });
      setA(v.assignment.assignment);
      setSaid(v.correct ? `Question ${q.id}: right (within the tolerance).` : `Question ${q.id}: not yet. Look again at the result and try once more.`);
      onChanged();
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const all = procedures();
  return (
    <Modal
      title={editing ? 'Set the Assignment' : (a?.title ?? 'Assignment')}
      onClose={onClose}
      width={700}
      footer={
        editing ? (
          <>
            {a && (
              <button type="button" className="btn" onClick={() => save(true)}>
                Remove the assignment
              </button>
            )}
            <button type="button" className="btn" onClick={() => setEditing(false)}>
              Cancel
            </button>
            <button type="button" className="btn primary" onClick={() => save()}>
              Save the assignment
            </button>
          </>
        ) : (
          <>
            <button type="button" className="btn" onClick={edit}>
              {a ? 'Change (instructor)…' : 'Set an assignment (instructor)…'}
            </button>
            <button type="button" className="btn primary" onClick={onClose}>
              Close
            </button>
          </>
        )
      }
    >
      {a === undefined && <p>Loading…</p>}
      {!editing && a === null && <p>This project has no assignment. An instructor sets one here and shares the saved project; students open it and answer in it.</p>}
      {!editing && a && (
        <>
          {a.set_with && a.running && a.set_with !== a.running && (
            <p className="fieldhint" role="note">
              Your instructor set this assignment with PrismStatistics {a.set_with}; this is {a.running}. If the class uses the teaching release, Help › Check for Updates › The teaching release installs it.
            </p>
          )}
          {a.instructions && <p style={{ whiteSpace: 'pre-wrap', marginTop: 0 }}>{a.instructions}</p>}
          {a.practice && (
            <p>
              <button type="button" className="btn" onClick={onPractice}>
                Get my practice data…
              </button>
            </p>
          )}
          {a.allowed.length > 0 && <p className="fieldhint">Procedures for this assignment: {a.allowed.map((c) => all.find((p) => p.command === c)?.label ?? c).join(', ')}. Others are dimmed in the menus.</p>}
          {a.questions.length > 0 && (
            <table className="assigntable">
              <thead>
                <tr>
                  <th scope="col">Question</th>
                  <th scope="col">Your answer</th>
                  <th scope="col">
                    <span className="sr">Check</span>
                  </th>
                  <th scope="col">So far</th>
                </tr>
              </thead>
              <tbody>
                {a.questions.map((q) => (
                  <tr key={q.id}>
                    <th scope="row">
                      {q.id}. {q.prompt}
                    </th>
                    <td>
                      <input aria-label={`Answer to question ${q.id}`} inputMode="decimal" value={answers[q.id] ?? (q.given != null ? String(q.given) : '')} onChange={(e) => setAnswers({ ...answers, [q.id]: e.target.value })} style={{ width: 100 }} onKeyDown={(e) => e.key === 'Enter' && check(q)} />
                    </td>
                    <td>
                      <button type="button" className="btn small" disabled={!(answers[q.id] ?? '').trim()} onClick={() => check(q)}>
                        Check
                      </button>
                    </td>
                    <td>{q.correct == null ? 'Not answered' : `${q.correct ? 'Right' : 'Not yet'} (${q.tries} ${q.tries === 1 ? 'try' : 'tries'})`}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          <p className="fieldhint">Each answer you check goes into the process record, with whether it was within the tolerance.</p>
          {a.locked && (
            <label className="field">
              <span>Instructor passphrase (to change it)</span>
              <input type="password" value={unlock} onChange={(e) => setUnlock(e.target.value)} style={{ width: 200 }} />
            </label>
          )}
        </>
      )}
      {editing && (
        <>
          <label className="field">
            <span>Title</span>
            <input value={title} onChange={(e) => setTitle(e.target.value)} autoFocus />
          </label>
          <label className="field">
            <span>Instructions</span>
            <textarea rows={4} value={instructions} onChange={(e) => setInstructions(e.target.value)} />
          </label>
          <fieldset>
            <legend>Procedures it allows (none checked: all of them)</legend>
            <div className="checkcols">
              {all.map((p) => (
                <label key={p.command} className="check">
                  <input type="checkbox" checked={allowed.includes(p.command)} onChange={(e) => setAllowed((s) => (e.target.checked ? [...s, p.command] : s.filter((c) => c !== p.command)))} />
                  <span>{p.label}</span>
                </label>
              ))}
            </div>
          </fieldset>
          <fieldset>
            <legend>Questions</legend>
            <p className="fieldhint" style={{ marginTop: 0 }}>
              A key is a number, or an analysis as a script line (paste it from the dialog) and the result value to read, such as <code>score.mean</code>: then each student's key comes from their own data.
            </p>
            {drafts.map((d, i) => {
              const set = (patch: Partial<Draft>) => setDrafts(drafts.map((x, j) => (j === i ? { ...x, ...patch } : x)));
              return (
                <div key={i} className="assignq">
                  <label className="field">
                    <span>No.</span>
                    <input value={d.id} onChange={(e) => set({ id: e.target.value })} style={{ width: 50 }} />
                  </label>
                  <label className="field grow">
                    <span>Question</span>
                    <input value={d.prompt} onChange={(e) => set({ prompt: e.target.value })} />
                  </label>
                  <label className="field">
                    <span>Key (number)</span>
                    <input inputMode="decimal" value={d.key} disabled={!!d.line.trim()} onChange={(e) => set({ key: e.target.value })} style={{ width: 90 }} />
                  </label>
                  <label className="field grow">
                    <span>or from an analysis (script line)</span>
                    <input value={d.line} onChange={(e) => set({ line: e.target.value })} spellCheck={false} />
                  </label>
                  <label className="field">
                    <span>Value</span>
                    <input value={d.field} disabled={!d.line.trim()} onChange={(e) => set({ field: e.target.value })} style={{ width: 130 }} spellCheck={false} />
                  </label>
                  <label className="field">
                    <span>Tolerance</span>
                    <input inputMode="decimal" value={d.tolerance} onChange={(e) => set({ tolerance: e.target.value })} style={{ width: 70 }} />
                  </label>
                  <label className="check">
                    <input type="checkbox" checked={d.relative} onChange={(e) => set({ relative: e.target.checked })} />
                    <span>as a share of the key</span>
                  </label>
                  <button type="button" className="btn small" aria-label={`Remove question ${d.id}`} onClick={() => setDrafts(drafts.filter((_, j) => j !== i))}>
                    Remove
                  </button>
                </div>
              );
            })}
            <button type="button" className="btn small" onClick={() => setDrafts([...drafts, { id: String(drafts.length + 1), prompt: '', key: '', line: '', field: '', tolerance: '0.01', relative: false }])}>
              Add a question
            </button>
          </fieldset>
          <fieldset>
            <legend>
              <label className="check">
                <input type="checkbox" checked={!!practice} onChange={(e) => setPractice(e.target.checked ? { template: 'two_groups', n: 30, effect: 0.5, seed: Math.floor(Math.random() * 1e9) } : null)} />
                <span>Practice data: each student gets their own, from their name or ID</span>
              </label>
            </legend>
            {practice && (
              <>
                <PracticeFields spec={practice} onChange={setPractice} />
                <label className="field">
                  <span>Seed of the assignment</span>
                  <input inputMode="numeric" value={String(practice.seed ?? '')} onChange={(e) => setPractice({ ...practice, seed: Number(e.target.value) })} style={{ width: 120 }} />
                </label>
              </>
            )}
          </fieldset>
          <label className="field">
            <span>{a?.locked ? 'New passphrase (empty: keep the lock)' : 'Passphrase to lock it (optional)'}</span>
            <input type="password" value={lock} onChange={(e) => setLock(e.target.value)} style={{ width: 200 }} />
            <span className="fieldhint">Locked, the keys stay out of sight and only the passphrase changes the assignment. It keeps honest students honest; it isn't a security control, since the file can be read.</span>
          </label>
        </>
      )}
      {said && (
        <p className="fieldhint" role="status">
          {said}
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

/** The analysis command a menu item opens, for dimming what an assignment doesn't allow. */
export function commandOf(dialog: string): string {
  return ANALYSES[dialog]?.command ?? ({ ttest: 'ttest_independent' } as Record<string, string>)[dialog] ?? dialog;
}
