// Tools › Settings: text size, how Data View opens, and the confidence level new dialogs start with (settings.ts).

import { useEffect, useState } from 'react';
import { call } from '../bridge';
import { maskAccount } from '../format';
import { getSettings, saveSettings, DEFAULTS, type Settings } from '../settings';
import { Modal } from './Modal';

export function SettingsDialog({ onClose, onAi, onAssistant }: { onClose: () => void; onAi: () => void; onAssistant: () => void }) {
  const [s, setS] = useState<Settings>(getSettings());
  const [level, setLevel] = useState(String(s.level));
  const levelOk = /^\d+(\.\d+)?$/.test(level.trim()) && Number(level) >= 50 && Number(level) < 100;
  const save = () => {
    saveSettings({ ...s, level: Number(level) });
    onClose();
  };
  return (
    <Modal
      title="Settings"
      onClose={onClose}
      width={520}
      footer={
        <>
          <button type="button" className="btn" onClick={() => (setS(DEFAULTS), setLevel(String(DEFAULTS.level)))}>
            Restore defaults
          </button>
          <span style={{ flex: 1 }} />
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" disabled={!levelOk} onClick={save}>
            Save
          </button>
        </>
      }
    >
      <div className="settings">
        <fieldset>
          <legend>Text size</legend>
          {([100, 115, 130] as const).map((n) => (
            <label key={n} className="radio">
              <input type="radio" name="textSize" checked={s.textSize === n} onChange={() => setS({ ...s, textSize: n })} />
              {n === 100 ? 'Standard' : n === 115 ? 'Larger (115%)' : 'Largest (130%), for a projector'}
            </label>
          ))}
        </fieldset>
        <StorageSection />
        <fieldset>
          <legend>Start-up</legend>
          <label className="switch">
            <input type="checkbox" checked={s.showWelcome} onChange={(e) => setS({ ...s, showWelcome: e.target.checked })} />
            Open on the welcome screen (off: open on Data View)
          </label>
        </fieldset>
        <fieldset>
          <legend>Data View</legend>
          <label className="switch">
            <input type="checkbox" checked={s.valueLabels} onChange={(e) => setS({ ...s, valueLabels: e.target.checked })} />
            Show value labels when it opens
          </label>
          <label className="switch">
            <input type="checkbox" checked={s.browseOnly} onChange={(e) => setS({ ...s, browseOnly: e.target.checked })} />
            Open browse-only, so cells can't be changed by accident
          </label>
          <label className="switch">
            <input type="checkbox" checked={s.oneCase} onChange={(e) => setS({ ...s, oneCase: e.target.checked })} />
            Show one case at a time, as a form (easier with a screen reader)
          </label>
        </fieldset>
        <fieldset>
          <legend>Analyses</legend>
          <label className="field">
            <span>Confidence level new dialogs start with (%)</span>
            <input inputMode="decimal" value={level} onChange={(e) => setLevel(e.target.value)} aria-invalid={!levelOk} style={{ width: 90 }} />
          </label>
          {!levelOk && <p className="fieldhint">Type a level of at least 50 and under 100, such as 95 or 99.</p>}
          <p className="fieldhint">Each dialog can still change it. Results already run keep the level they used. Decimal places follow APA style for each statistic, so the output and every export always match.</p>
        </fieldset>
        <fieldset>
          <legend>Other settings</legend>
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            <button type="button" className="btn" onClick={onAi}>
              AI writing (experimental)…
            </button>
            <button type="button" className="btn" onClick={onAssistant}>
              Connect an AI assistant…
            </button>
          </div>
        </fieldset>
        <p className="fieldhint">Settings belong to you on this computer, not to a project, and apply from the next dialog or Data View you open.</p>
      </div>
    </Modal>
  );
}

type Storage = { recovery: { folder: string | null; files: number; bytes: number }; leftovers: { files: number; bytes: number }; backup: { file: string; bytes: number } | null; cleared?: number };

const size = (b: number) => (b < 1024 ? `${b} bytes` : b < 1024 * 1024 ? `${(b / 1024).toFixed(0)} KB` : `${(b / 1024 / 1024).toFixed(1)} MB`);

/** Storage (PERF-03): what PrismStatistics keeps besides your files, and clearing what can go. */
function StorageSection() {
  const [st, setSt] = useState<Storage | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  useEffect(() => {
    call<Storage>('storage').then(setSt, () => setSt(null));
  }, []);
  const clear = async (what: 'recovery' | 'leftovers' | 'checks', words: string) => {
    try {
      const r = await call<Storage>('clear_storage', { what });
      setSt(r);
      setSaid(what === 'checks' ? 'Results will be checked afresh.' : `Cleared ${r.cleared ?? 0} ${words}.`);
    } catch (e) {
      setSaid((e as Error).message);
    }
  };
  if (!st) return null;
  return (
    <fieldset>
      <legend>Storage</legend>
      <p className="fieldhint" style={{ margin: 0 }}>
        Besides your own files, PrismStatistics keeps copies for recovery after a crash. Clearing them never touches your data files, projects or their backups.
      </p>
      <div className="storagerow">
        <span>
          Recovery copies from windows that closed or crashed: {st.recovery.files ? `${st.recovery.files} file${st.recovery.files === 1 ? '' : 's'}, ${size(st.recovery.bytes)}` : 'none'}
          {st.recovery.folder ? <small className="fieldhint"> in {maskAccount(st.recovery.folder)}</small> : null}
        </span>
        <button type="button" className="btn" disabled={!st.recovery.files} onClick={() => clear('recovery', 'recovery files')}>
          Clear
        </button>
      </div>
      <div className="storagerow">
        <span>Temporary files a stopped save left beside this project: {st.leftovers.files ? `${st.leftovers.files}, ${size(st.leftovers.bytes)}` : 'none'} (they are also cleared when the project is opened or saved)</span>
        <button type="button" className="btn" disabled={!st.leftovers.files} onClick={() => clear('leftovers', 'temporary files')}>
          Clear
        </button>
      </div>
      <div className="storagerow">
        <span>Which results are out of date is remembered while the program runs, so they aren't checked again and again.</span>
        <button type="button" className="btn" onClick={() => clear('checks', '')}>
          Check again
        </button>
      </div>
      {st.backup && <p className="fieldhint">This project's backup, {st.backup.file} ({size(st.backup.bytes)}), is the file as it was before the last save. It is kept, not cleared here.</p>}
      {said && (
        <p className="fieldhint" role="status">
          {said}
        </p>
      )}
    </fieldset>
  );
}
