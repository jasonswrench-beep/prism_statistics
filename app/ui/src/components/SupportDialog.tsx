// Help › Create Support Bundle (ARCH-08): the parts to include, exactly what will be written, and a file the person
// saves and sends themselves. Nothing is sent anywhere by PrismStatistics.

import { useEffect, useState } from 'react';
import { call, inTauri } from '../bridge';
import { download } from '../files';
import { getSettings } from '../settings';
import { Modal } from './Modal';

const PARTS: { key: string; label: string; hint: string; on: boolean }[] = [
  { key: 'system', label: 'Program and computer', hint: 'Version, operating system, processors, free memory.', on: true },
  { key: 'project', label: 'The open project’s shape', hint: 'How many cases and variables of each kind, which commands were run, and each result’s method and version. No names, labels, values or settings.', on: true },
  { key: 'settings', label: 'Your preferences', hint: 'Text size, how Data View opens and the like.', on: true },
  { key: 'errors', label: 'Recent error messages', hint: 'The last messages for failed commands, with folders masked. They can name a variable or quote a value, so check them in the preview.', on: false },
];

export function SupportDialog({ onClose, say }: { onClose: () => void; say: (m: string) => void }) {
  const [parts, setParts] = useState<string[]>(PARTS.filter((p) => p.on).map((p) => p.key));
  const [preview, setPreview] = useState<{ text: string; file_name: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const settings = (() => {
    const { updateLastCheck: _, ...rest } = getSettings();
    return rest;
  })();
  useEffect(() => {
    call<{ text: string; file_name: string }>('support_bundle', { parts, settings }).then(setPreview, (e: Error) => setError(e.message));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [parts]);
  const save = async () => {
    if (!preview) return;
    try {
      if (inTauri()) {
        const { save: choose } = await import('@tauri-apps/plugin-dialog');
        const path = await choose({ defaultPath: preview.file_name, filters: [{ name: 'Support bundle', extensions: ['json'] }] });
        if (!path) return;
        await call('support_bundle', { parts, settings, path });
        say('Saved the support bundle. It was not sent anywhere; attach it yourself if you ask for help.');
      } else {
        download(preview.file_name, btoa(unescape(encodeURIComponent(preview.text))), 'application/json');
        say('Saved the support bundle. It was not sent anywhere.');
      }
      onClose();
    } catch (e) {
      setError((e as Error).message);
    }
  };
  return (
    <Modal
      title="Create Support Bundle"
      onClose={onClose}
      width={720}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" disabled={!preview || !parts.length} onClick={save}>
            Save…
          </button>
        </>
      }
    >
      <p className="fieldhint" style={{ marginTop: 0 }}>
        A file to send with a question about a problem. It holds no data. Choose what goes in, read it below, and save it; PrismStatistics never sends it anywhere.
      </p>
      <fieldset>
        <legend>Include</legend>
        {PARTS.map((p) => (
          <label key={p.key} className="check">
            <input type="checkbox" checked={parts.includes(p.key)} onChange={(e) => setParts((x) => (e.target.checked ? [...x, p.key] : x.filter((k) => k !== p.key)))} />
            <span>
              {p.label} <span className="fieldhint">{p.hint}</span>
            </span>
          </label>
        ))}
      </fieldset>
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
      <label className="fieldlabel" htmlFor="bundlePreview">
        What will be saved
      </label>
      <textarea id="bundlePreview" className="textinput wide" readOnly rows={14} value={preview?.text ?? ''} style={{ fontFamily: 'var(--mono, monospace)', fontSize: 12 }} />
    </Modal>
  );
}
