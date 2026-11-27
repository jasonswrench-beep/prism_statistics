// File › Convert Files: data files from one format to another (to a project, or a project back to a data file) without
// opening them. The open dataset is not touched. Each file's result says what the new format couldn't keep.

import { useEffect, useState } from 'react';
import { call, inTauri } from '../bridge';
import { fileName, pathsFrom } from '../format';
import { Modal } from './Modal';

interface Target {
  key: string;
  ext: string;
  words: string;
}

export interface Outcome {
  input: string;
  output: string | null;
  rows: number;
  variables: number;
  notes: string[];
  error: string | null;
}

/** The file types the converter reads (the same as File › Open Data, plus projects). */
export const READS = ['pstat', 'sav', 'zsav', 'dta', 'sas7bdat', 'xlsx', 'xlsm', 'csv', 'tsv', 'tab', 'txt', 'dat', 'jasp', 'json'];

export function ConvertDialog({ onClose }: { onClose: () => void }) {
  const desktop = inTauri();
  const [targets, setTargets] = useState<Target[]>([]);
  const [format, setFormat] = useState('pstat');
  const [files, setFiles] = useState<string[]>([]);
  const [typed, setTyped] = useState('');
  const [folder, setFolder] = useState('');
  const [replace, setReplace] = useState(false);
  const [busy, setBusy] = useState(false);
  const [outcomes, setOutcomes] = useState<Outcome[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    call<Target[]>('convert_targets').then(setTargets, (e: Error) => setError(e.message));
  }, []);

  const chosen = desktop ? files : pathsFrom(typed);

  const addFiles = async () => {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const picked = await open({ multiple: true, directory: false, filters: [{ name: 'Data files and projects', extensions: READS }] });
    const list = Array.isArray(picked) ? picked : typeof picked === 'string' ? [picked] : [];
    setFiles((f) => [...f, ...list.filter((p) => !f.includes(p))]);
    setOutcomes(null);
  };
  const chooseFolder = async () => {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === 'string') setFolder(picked);
  };
  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await call<{ outcomes: Outcome[] }>('convert_files', { paths: chosen, format, folder: folder.trim() || null, replace });
      setOutcomes(r.outcomes);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const done = outcomes?.filter((o) => o.output).length ?? 0;

  return (
    <Modal
      title="Convert Files"
      onClose={onClose}
      width={640}
      footer={
        <>
          <span style={{ flex: 1 }} />
          <button type="button" className="btn primary" disabled={busy || chosen.length === 0} onClick={run}>
            {busy ? 'Converting…' : chosen.length > 1 ? `Convert ${chosen.length} files` : 'Convert'}
          </button>
          <button type="button" className="btn" onClick={onClose}>
            Close
          </button>
        </>
      }
    >
      <p className="fieldhint">Converts data files and projects without opening them; the data you have open is not changed. Any file PrismStatistics opens can become a project, and a project or any of those files can become a .sav, .dta, workbook or text file. Each new file is written beside its original, under the same name, unless you choose a folder.</p>
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
      <div className="fieldlabel" id="cvFiles">
        Files
      </div>
      {desktop ? (
        <>
          {files.length > 0 && (
            <ul className="convertlist" aria-labelledby="cvFiles">
              {files.map((f) => (
                <li key={f}>
                  <span title={f}>{fileName(f)}</span>
                  <button type="button" className="btn small" aria-label={`Remove ${fileName(f)}`} onClick={() => (setFiles(files.filter((x) => x !== f)), setOutcomes(null))}>
                    Remove
                  </button>
                </li>
              ))}
            </ul>
          )}
          <button type="button" className="btn" onClick={addFiles} autoFocus>
            Add files…
          </button>
        </>
      ) : (
        <>
          <textarea id="cvPaths" className="textinput wide" rows={4} aria-labelledby="cvFiles cvPathsHint" value={typed} onChange={(e) => (setTyped(e.target.value), setOutcomes(null))} spellCheck={false} autoFocus />
          <div className="fieldhint" id="cvPathsHint">
            The full path of each file, one to a line.
          </div>
        </>
      )}
      <label className="fieldlabel" htmlFor="cvFormat">
        Convert to
      </label>
      <select id="cvFormat" value={format} onChange={(e) => (setFormat(e.target.value), setOutcomes(null))}>
        {targets.map((t) => (
          <option key={t.key} value={t.key}>
            {t.words}
          </option>
        ))}
      </select>
      <div className="fieldhint">A .sas7bdat file can be read but not written: its layout isn’t published, and a file written from a guess at it could be misread without warning. For a program that works with .sas7bdat files, convert to .xlsx or .csv, which it can open.</div>
      <label className="fieldlabel" htmlFor="cvFolder">
        Folder for the new files <span className="fieldhint">Leave it empty to write each new file beside its original.</span>
      </label>
      <span style={{ display: 'flex', gap: 8 }}>
        <input id="cvFolder" className="textinput wide" type="text" value={folder} onChange={(e) => setFolder(e.target.value)} spellCheck={false} />
        {desktop && (
          <button type="button" className="btn" onClick={chooseFolder}>
            Choose…
          </button>
        )}
      </span>
      <label className="check">
        <input type="checkbox" checked={replace} onChange={(e) => setReplace(e.target.checked)} /> Replace files that already exist
      </label>
      {outcomes && (
        <section aria-live="polite" aria-label="Results">
          <h3>
            {done} of {outcomes.length} converted
          </h3>
          <ul className="convertresults">
            {outcomes.map((o) => (
              <li key={o.input} className={o.error ? 'failed' : 'ok'}>
                <strong>{fileName(o.input)}</strong>{' '}
                {o.output ? (
                  <>
                    → {fileName(o.output)} ({o.rows} cases, {o.variables} variables)
                  </>
                ) : (
                  <>not converted. {o.error}</>
                )}
                {o.notes.length > 0 && (
                  <ul>
                    {o.notes.map((n) => (
                      <li key={n}>{n}</li>
                    ))}
                  </ul>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
    </Modal>
  );
}
