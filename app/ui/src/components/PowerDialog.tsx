// Analyze › Power Analysis…: the sample size a planned study needs, or the power a planned sample has. Needs no data.
// The effect is entered as a standardized size or in raw units (05 §1: no "small, medium, large" shortcuts).

import { useState } from 'react';
import { call } from '../bridge';
import type { OutputItem } from '../types';
import { Modal } from './Modal';
import { OtherApp } from './OtherApp';

type Test = 'one_sample' | 'paired' | 'independent' | 'anova' | 'correlation' | 'one_proportion' | 'two_proportions';

const TESTS: { value: Test; label: string }[] = [
  { value: 'independent', label: 'Independent-samples t test (two groups)' },
  { value: 'paired', label: 'Paired-samples t test' },
  { value: 'one_sample', label: 'One-sample t test' },
  { value: 'anova', label: 'One-way ANOVA' },
  { value: 'correlation', label: 'Pearson correlation' },
  { value: 'two_proportions', label: 'Two proportions' },
  { value: 'one_proportion', label: 'One proportion' },
];

const isT = (t: Test) => t === 'independent' || t === 'paired' || t === 'one_sample';
const isP = (t: Test) => t === 'one_proportion' || t === 'two_proportions';
const grouped = (t: Test) => t === 'independent' || t === 'anova' || t === 'two_proportions';
const twoGroups = (t: Test) => t === 'independent' || t === 'two_proportions';

export function PowerDialog({ initial, onClose, onDone, onPaste }: { initial?: Record<string, unknown>; onClose: () => void; onDone: (items: OutputItem[]) => void; onPaste?: (command: string, args: unknown) => void }) {
  const a = initial ?? {};
  const given = (k: string) => (a[k] == null ? undefined : String(a[k]));
  const [test, setTest] = useState<Test>((a.test as Test) ?? 'independent');
  const [solve, setSolve] = useState<'n' | 'power' | 'effect'>((a.solve_for as 'n' | 'power' | 'effect') ?? 'n');
  const [source, setSource] = useState<string>((a.effect_source as string) ?? 'unstated');
  const [raw, setRaw] = useState(a.effect_size == null);
  const [oneSided, setOneSided] = useState(a.one_sided === true);
  const DEFAULTS: Record<string, string> = { es: '0.5', diff: '5', sd: '10', means: '10, 12, 14', groups: '3', p1: '0.6', p2: '0.4', r: '0.3', alpha: '0.05', power: '0.80', n: '50', ratio: '1' };
  const [f, setF] = useState<Record<string, string>>({
    es: (a.test !== 'correlation' && given('effect_size')) || '0.5',
    diff: given('mean_difference') ?? '5',
    sd: given('sd') ?? '10',
    means: Array.isArray(a.means) ? a.means.join(', ') : '10, 12, 14',
    groups: given('groups') ?? '3',
    p1: given('p1') ?? '0.6',
    p2: given('p2') ?? '0.4',
    r: (a.test === 'correlation' && given('effect_size')) || '0.3',
    alpha: given('alpha') ?? '0.05',
    power: given('power') ?? '0.80',
    n: given('n') ?? '50',
    ratio: given('ratio') ?? '1',
  });
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const set = (k: string) => (e: React.ChangeEvent<HTMLInputElement>) => setF({ ...f, [k]: e.target.value });
  const field = (k: string, label: string, hint?: string) => (
    <label className="powerfield" key={k}>
      <span>{label}</span>
      <input className="textinput" inputMode="decimal" style={{ width: 120 }} value={f[k]} onChange={set(k)} />
      {hint && <span className="fieldhint">{hint}</span>}
    </label>
  );
  const symbol = isT(test) ? 'd' : test === 'anova' ? 'f' : test === 'correlation' ? 'r' : 'h';

  const build = (): Record<string, unknown> | string => {
    const num = (k: string, what: string) => {
      const v = Number(f[k]);
      if (f[k].trim() === '' || !Number.isFinite(v)) throw new Error(`${what} must be a number.`);
      return v;
    };
    try {
      const args: Record<string, unknown> = { test, solve_for: solve, alpha: num('alpha', 'Alpha') };
      if (solve !== 'power') args.power = num('power', 'Power');
      if (solve !== 'n') args.n = Math.round(num('n', 'The sample size'));
      if (oneSided && test !== 'anova') args.one_sided = true;
      if (twoGroups(test)) {
        const ratio = num('ratio', 'The allocation ratio');
        if (!(ratio > 0 && ratio <= 100)) throw new Error('The allocation ratio must be above 0 and at most 100.');
        if (ratio !== 1) args.ratio = ratio;
      }
      // A sensitivity analysis finds the effect, so none is given (ANOVA still needs its number of groups).
      if (solve === 'effect') {
        if (test === 'anova') args.groups = Math.round(num('groups', 'The number of groups'));
        return args;
      }
      if (source !== 'unstated') args.effect_source = source;
      if (test === 'correlation') args.effect_size = num('r', 'The correlation');
      else if (!raw) {
        args.effect_size = num('es', `Cohen's ${symbol}`);
        if (test === 'anova') args.groups = Math.round(num('groups', 'The number of groups'));
      } else if (isT(test)) {
        args.mean_difference = num('diff', 'The mean difference');
        args.sd = num('sd', 'The SD');
      } else if (test === 'anova') {
        const means = f.means.split(/[,;\s]+/).filter(Boolean).map(Number);
        if (means.length < 2 || means.some((m) => !Number.isFinite(m))) throw new Error('Give at least two group means, separated by commas.');
        args.means = means;
        args.sd = num('sd', 'The SD');
      } else if (isP(test)) {
        args.p1 = num('p1', 'The first proportion');
        args.p2 = num('p2', 'The second proportion');
      }
      return args;
    } catch (e) {
      return (e as Error).message;
    }
  };

  const run = async () => {
    const args = build();
    if (typeof args === 'string') return setError(args);
    setRunning(true);
    setError(null);
    try {
      onDone(await call<OutputItem[]>('power', args));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setRunning(false);
    }
  };

  return (
    <Modal
      title="Power Analysis"
      width={600}
      onClose={onClose}
      footer={
        <>
          {/* Reset, as the other dialogs have: the defaults, not the settings it was opened with. */}
          <button type="button" className="btn" onClick={() => (setTest('independent'), setSolve('n'), setSource('unstated'), setRaw(true), setOneSided(false), setF(DEFAULTS), setError(null))}>
            Reset
          </button>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          {onPaste && (
            <button
              type="button"
              className="btn"
              title="Add this analysis to the script without running it"
              onClick={() => {
                const args = build();
                if (typeof args === 'string') setError(args);
                else onPaste('power', args);
              }}
            >
              Paste
            </button>
          )}
          <button type="button" className="btn primary" onClick={run} disabled={running}>
            {running ? 'Working…' : 'Run'}
          </button>
        </>
      }
    >
      <div className="powergrid">
        <label className="powerfield">
          <span>Test</span>
          <select className="textinput" value={test} onChange={(e) => setTest(e.target.value as Test)}>
            {TESTS.map((t) => (
              <option key={t.value} value={t.value}>
                {t.label}
              </option>
            ))}
          </select>
        </label>
        <fieldset className="powerset">
          <legend>Find</legend>
          <label className="radio">
            <input type="radio" name="solve" checked={solve === 'n'} onChange={() => setSolve('n')} /> <span>The sample size needed</span>
          </label>
          <label className="radio">
            <input type="radio" name="solve" checked={solve === 'power'} onChange={() => setSolve('power')} /> <span>The power of a sample size</span>
          </label>
          <label className="radio">
            <input type="radio" name="solve" checked={solve === 'effect'} onChange={() => setSolve('effect')} /> <span>The smallest effect a sample size detects (sensitivity)</span>
          </label>
        </fieldset>
        {solve !== 'effect' && (
          <label className="powerfield">
            <span>The effect size comes from</span>
            <select className="textinput" value={source} onChange={(e) => setSource(e.target.value)}>
              <option value="unstated">Not said</option>
              <option value="prior">Earlier studies or a meta-analysis</option>
              <option value="smallest">The smallest effect that would matter</option>
              <option value="this_study">This study&rsquo;s own results (observed power)</option>
            </select>
          </label>
        )}
        {solve !== 'effect' && test !== 'correlation' && (
          <fieldset className="powerset">
            <legend>Give the effect as</legend>
            <label className="radio">
              <input type="radio" name="raw" checked={raw} onChange={() => setRaw(true)} />{' '}
              <span>{isT(test) ? 'A mean difference and SD' : test === 'anova' ? 'Group means and the SD within groups' : 'Proportions'}</span>
            </label>
            <label className="radio">
              <input type="radio" name="raw" checked={!raw} onChange={() => setRaw(false)} /> <span>Cohen&rsquo;s {symbol}</span>
            </label>
          </fieldset>
        )}
        {solve !== 'effect' && test === 'correlation' && field('r', 'Expected correlation (r)')}
        {solve !== 'effect' && test !== 'correlation' && !raw && field('es', `Cohen’s ${symbol}`)}
        {test === 'anova' && (solve === 'effect' || !raw) && field('groups', 'Number of groups')}
        {solve !== 'effect' && isT(test) && raw && field('diff', test === 'one_sample' ? 'Difference from the test value' : test === 'paired' ? 'Mean of the differences' : 'Difference between the group means')}
        {solve !== 'effect' && isT(test) && raw && field('sd', test === 'paired' ? 'SD of the differences' : test === 'independent' ? 'SD within each group' : 'SD of the scores')}
        {solve !== 'effect' && test === 'anova' && raw && field('means', 'Expected group means', 'separated by commas')}
        {solve !== 'effect' && test === 'anova' && raw && field('sd', 'SD within each group')}
        {solve !== 'effect' && isP(test) && raw && field('p1', test === 'one_proportion' ? 'Expected proportion' : 'Proportion in group 1')}
        {solve !== 'effect' && isP(test) && raw && field('p2', test === 'one_proportion' ? 'Proportion it is compared with' : 'Proportion in group 2')}
        {field('alpha', test === 'anova' ? 'Alpha' : oneSided ? 'Alpha (one-sided)' : 'Alpha (two-sided)')}
        {test !== 'anova' && (
          <label className="powerfield">
            <span>Sides</span>
            <span>
              <input type="checkbox" checked={oneSided} onChange={(e) => setOneSided(e.target.checked)} /> One-sided test, in the direction of the effect
            </span>
          </label>
        )}
        {twoGroups(test) && field('ratio', 'Allocation ratio (group 2 ÷ group 1)', '1 for equal groups; 2 puts twice as many in group 2')}
        {solve !== 'power' && field('power', 'Power wanted')}
        {solve !== 'n' && field('n', twoGroups(test) && f.ratio.trim() !== '1' ? 'N in group 1' : grouped(test) ? 'N per group' : test === 'paired' ? 'Number of pairs' : 'N')}
      </div>
      <p className="fieldhint">Base the effect on earlier studies or on the smallest effect that would matter, not on a label like &ldquo;medium&rdquo;. A one-sided test needs the direction fixed before the data are seen.</p>
      <OtherApp id="power" />
      {error && (
        <p role="alert" className="errbox">
          {error}
        </p>
      )}
    </Modal>
  );
}
