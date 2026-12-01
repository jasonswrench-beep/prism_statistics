// Tools › Run R Code (T7-08): the user's own R code, run by the R on this computer on a copy of the data, with what it
// prints and the tables it hands to prism_table() brought back as a result labeled "computed outside PrismStatistics".

import { useEffect, useState } from 'react';
import { call } from '../bridge';
import type { OutputItem } from '../types';
import { Modal } from './Modal';

const EXAMPLE = `# The data are in d (every case, codes as values).
summary(d)
# Hand a table back to PrismStatistics:
# prism_table(aggregate(score ~ group, data = d, FUN = mean), "Mean score by group")`;

export function RCodeDialog({ onClose, onDone }: { onClose: () => void; onDone: (items: OutputItem[]) => void }) {
  const [status, setStatus] = useState<{ found: boolean; path: string | null } | null>(null);
  const [code, setCode] = useState(EXAMPLE);
  const [title, setTitle] = useState('');
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    call<{ found: boolean; path: string | null }>('r_status', {}).then(setStatus, () => setStatus({ found: false, path: null }));
  }, []);
  const run = async () => {
    setRunning(true);
    setError(null);
    try {
      onDone(await call<OutputItem[]>('r_run', { code, title }));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setRunning(false);
    }
  };
  return (
    <Modal
      title="Run R Code"
      onClose={onClose}
      width={760}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" onClick={run} disabled={running || !status?.found || !code.trim()}>
            {running ? 'Running in R…' : 'Run'}
          </button>
        </>
      }
    >
      <p className="fieldhint" style={{ marginTop: 0 }}>
        Runs your R code in R on this computer, on a copy of the data in <code>d</code>. What R prints, and every table you pass to <code>prism_table(x, "title")</code>, comes back as a result marked <b>computed outside PrismStatistics</b>: PrismStatistics doesn't check those numbers. Plots aren't brought back. R is stopped after two minutes.
      </p>
      <p className="fieldhint">{status === null ? 'Looking for R…' : status.found ? `R: ${status.path}` : 'R wasn’t found on this computer. Install R, or set PRISM_RSCRIPT to the path of Rscript, then open this again.'}</p>
      <label className="field">
        <span>Title of the result (optional)</span>
        <input value={title} onChange={(e) => setTitle(e.target.value)} />
      </label>
      <label htmlFor="rcode" className="fieldlabel">
        R code
      </label>
      <textarea id="rcode" className="codebox" rows={14} value={code} onChange={(e) => setCode(e.target.value)} spellCheck={false} />
      <p className="fieldhint">The code is kept in the project's record, so Run again repeats it and the R script export includes it. A project you receive never runs R code by itself: only Run or Run again does.</p>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}
