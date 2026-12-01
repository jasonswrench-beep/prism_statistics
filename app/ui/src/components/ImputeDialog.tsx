// Analyze › Missing Values › Impute Missing Values (DAT-12): the completed datasets kept as data, one under another
// (imp 0 is the data as they were, then each imputation), the layout R's mice reads back with as.mids.

import { useState } from 'react';
import { call } from '../bridge';
import type { DatasetInfo, ProjectState } from '../types';
import { Modal } from './Modal';

export function ImputeDialog({ dataset, onClose, onDone }: { dataset: DatasetInfo; onClose: () => void; onDone: (r: { dataset: DatasetInfo; state: ProjectState; cases: number; imputations: number; seed: number }) => void }) {
  const numeric = dataset.variables.filter((v) => v.type === 'numeric');
  const [chosen, setChosen] = useState<string[]>(() => numeric.filter((v) => v.empty > 0).map((v) => v.name));
  const [method, setMethod] = useState<'pmm' | 'norm'>('pmm');
  const [m, setM] = useState('20');
  const [iterations, setIterations] = useState('10');
  const [seed, setSeed] = useState('20260101');
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const run = async () => {
    setRunning(true);
    setError(null);
    try {
      onDone(await call('impute_missing', { variables: chosen, method, imputations: Number(m), iterations: Number(iterations), seed: Number(seed) }));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setRunning(false);
    }
  };
  return (
    <Modal
      title="Impute Missing Values"
      onClose={onClose}
      width={600}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" disabled={chosen.length < 2 || running} onClick={run}>
            {running ? 'Imputing…' : 'Impute'}
          </button>
        </>
      }
    >
      <p className="fieldhint" style={{ marginTop: 0 }}>
        Makes the completed datasets and opens them as new data, one under another: <code>imp</code> 0 is the data as they are, then each imputation, with <code>id</code> the case number. Analyze them with Split File by <code>imp</code>, or in R with mice::as.mids. The open data are offered for saving first.
      </p>
      <fieldset>
        <legend>Variables to impute together (each from the others)</legend>
        <div className="checkcols">
          {numeric.map((v) => (
            <label key={v.id} className="check">
              <input type="checkbox" checked={chosen.includes(v.name)} onChange={(e) => setChosen((c) => (e.target.checked ? [...c, v.name] : c.filter((n) => n !== v.name)))} />
              <span>
                {v.name} {v.empty ? <span className="fieldhint">({v.empty} missing)</span> : null}
              </span>
            </label>
          ))}
        </div>
      </fieldset>
      <fieldset>
        <legend>Method</legend>
        <label className="radio">
          <input type="radio" name="impmethod" checked={method === 'pmm'} onChange={() => setMethod('pmm')} />
          Predictive mean matching (keeps codes and 0/1 values valid)
        </label>
        <label className="radio">
          <input type="radio" name="impmethod" checked={method === 'norm'} onChange={() => setMethod('norm')} />
          Bayesian linear regression (continuous variables only)
        </label>
      </fieldset>
      <div className="importopts">
        <label className="field">
          <span>Imputations</span>
          <input inputMode="numeric" value={m} onChange={(e) => setM(e.target.value)} style={{ width: 70 }} />
        </label>
        <label className="field">
          <span>Iterations</span>
          <input inputMode="numeric" value={iterations} onChange={(e) => setIterations(e.target.value)} style={{ width: 70 }} />
        </label>
        <label className="field">
          <span>Seed</span>
          <input inputMode="numeric" value={seed} onChange={(e) => setSeed(e.target.value)} style={{ width: 130 }} />
        </label>
      </div>
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
    </Modal>
  );
}
