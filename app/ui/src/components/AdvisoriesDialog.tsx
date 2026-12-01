// Help › Numerical Advisories (T5-03): the maintainer's list of defects found in PrismStatistics's numbers, each naming
// the methods and method versions it affects. The installed program downloads it from the newest release, or opens a
// copy saved beside its signature, and checks the signature against the update key before reading it (app/src-tauri).
// Results in the open project that an advisory names are marked under their headings and in exports.

import { useEffect, useState } from 'react';
import { call, inTauri } from '../bridge';
import { Modal } from './Modal';

interface Advisory {
  id: string;
  title: string;
  method: string;
  method_versions: number[];
  programs: string;
  severity: string;
  summary: string;
  remedy: string;
  fixed_in: string;
}

interface View {
  loaded: boolean;
  verified: boolean;
  source: string;
  published: string | null;
  advisories: Advisory[];
  affected: { id: number; title: string; advisory: string }[];
  running: string;
}

export function AdvisoriesDialog({ onClose, onChanged }: { onClose: () => void; onChanged: () => void }) {
  const desktop = inTauri();
  const [view, setView] = useState<View | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    call<View>('advisories_get', {}).then(setView, (e: Error) => setError(e.message));
  }, []);
  const load = async (how: () => Promise<View>) => {
    setBusy(true);
    setError(null);
    try {
      setView(await how());
      onChanged();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const fetchNewest = () => load(() => call<View>('update.advisories', {}));
  const openSaved = async () => {
    if (desktop) {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const path = await open({ multiple: false, filters: [{ name: 'Advisories', extensions: ['json'] }] });
      if (typeof path === 'string') await load(() => call<View>('update.advisories_file', { path }));
    }
  };
  const openUnverified = (file: File) => load(async () => call<View>('advisories_load', { text: await file.text(), verified: false, source: file.name }));
  return (
    <Modal
      title="Numerical Advisories"
      onClose={onClose}
      width={680}
      footer={
        <>
          {desktop && (
            <>
              <button type="button" className="btn" onClick={openSaved} disabled={busy}>
                Open a saved list…
              </button>
              <button type="button" className="btn primary" onClick={fetchNewest} disabled={busy}>
                {busy ? 'Checking…' : 'Check the newest list'}
              </button>
            </>
          )}
          <button type="button" className="btn" onClick={onClose}>
            Close
          </button>
        </>
      }
    >
      <p style={{ marginTop: 0 }}>
        When a defect is found in PrismStatistics’s numbers, the maintainer publishes an advisory with the next release, naming the analyses and versions it affects and what to do. Checking downloads the list from the newest release (nothing about your work is sent) and checks that the maintainer signed it. Results in the open project that an advisory names are then marked, under their headings and in exports.
      </p>
      {!desktop && (
        <label className="field">
          <span>Open an advisories file (its signature can’t be checked here, so its notes say so)</span>
          <input type="file" accept=".json,application/json" onChange={(e) => e.target.files?.[0] && openUnverified(e.target.files[0])} />
        </label>
      )}
      {view && !view.loaded && <p className="fieldhint">No list has been checked in this session.</p>}
      {view?.loaded && (
        <>
          <p className="fieldhint" role="status">
            {view.advisories.length} advisor{view.advisories.length === 1 ? 'y' : 'ies'} from {view.source || 'a file'}
            {view.published ? `, published ${view.published}` : ''}; {view.verified ? 'the signature checks out' : 'the signature was not checked'}. This is PrismStatistics {view.running}.
          </p>
          {view.affected.length > 0 ? (
            <div className="errbox" role="alert">
              {view.affected.length} result{view.affected.length === 1 ? '' : 's'} in this project {view.affected.length === 1 ? 'is' : 'are'} named: {view.affected.map((a) => `${a.title} (${a.advisory})`).join('; ')}.
            </div>
          ) : (
            <p>No result in the open project is affected.</p>
          )}
          {view.advisories.map((a) => (
            <section key={a.id} className="planview">
              <h3 style={{ margin: '8px 0 4px', fontSize: 15 }}>
                {a.id}: {a.title}
              </h3>
              <p className="fieldhint" style={{ margin: 0 }}>
                {a.method} (method version {a.method_versions.join(', ')}){a.programs ? `; PrismStatistics ${a.programs}` : ''}
                {a.fixed_in ? `; fixed in ${a.fixed_in}` : ''}
                {a.severity ? `; ${a.severity}` : ''}
              </p>
              {a.summary && <p style={{ margin: '4px 0' }}>{a.summary}</p>}
              {a.remedy && <p style={{ margin: '4px 0' }}>{a.remedy}</p>}
            </section>
          ))}
        </>
      )}
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
    </Modal>
  );
}
