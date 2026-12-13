// The equivalence test (TOST) option of the t tests: two bounds, the smallest differences of interest below and above
// zero, in the variable's own units. Both empty means no equivalence test.

export { equivalenceBounds } from '../equivalence';

export function EquivalenceOption({ lo, hi, setLo, setHi, what }: { lo: string; hi: string; setLo: (s: string) => void; setHi: (s: string) => void; what: string }) {
  const on = !!(lo.trim() || hi.trim());
  return (
    <details className="opt">
      <summary>
        Equivalence test <span className="cur">{on ? `${lo || '?'} to ${hi || '?'}` : 'Off'}</span>
      </summary>
      <div className="optbody">
        <label>
          Lower bound <input className="textinput" inputMode="decimal" style={{ width: 80 }} value={lo} onChange={(e) => setLo(e.target.value)} />
        </label>{' '}
        <label>
          Upper bound <input className="textinput" inputMode="decimal" style={{ width: 80 }} value={hi} onChange={(e) => setHi(e.target.value)} />
        </label>
        <span className="fieldhint">
          Optional. The smallest differences that would matter, in the variable's units, set before looking at the data. Two one-sided tests (TOST) show whether {what} is
          inside them, with the 90% interval at a 95% level. Leave both empty for no equivalence test.
        </span>
      </div>
    </details>
  );
}
