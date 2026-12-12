// The checks before an export (OUT-05). Critical failures (results out of date, results that couldn't be computed)
// stop a final export; it can still go out labeled an incomplete diagnostic report. Warnings that need judgment
// (captions, alt text, cases left out) stay visible and can be acknowledged with a note, kept in the project.

import { useState } from 'react';
import { call } from '../bridge';
import { Modal } from './Modal';

/** How each format is named on its button: file types by their usual names, not their extensions in capitals. */
const FORMAT_NAMES: Record<string, string> = { docx: 'DOCX', html: 'HTML', pdf: 'PDF', md: 'Markdown', tex: 'LaTeX', slides: 'slides', r: 'R script', csv: 'CSV' };

export interface Check {
  id: number;
  key: string;
  text: string;
  acknowledged?: string | null;
}
export interface Checks {
  critical: Check[];
  warnings: Check[];
}

export function ExportCheckDialog({ checks, format, onExport, onClose }: { checks: Checks; format: string; onExport: (incomplete: boolean) => void; onClose: () => void }) {
  const [notes, setNotes] = useState<Record<string, string>>(() => Object.fromEntries(checks.warnings.map((w) => [w.key, w.acknowledged ?? ''])));
  const [saved, setSaved] = useState<Record<string, boolean>>(() => Object.fromEntries(checks.warnings.map((w) => [w.key, !!w.acknowledged])));
  const acknowledge = async (key: string) => {
    await call('export_acknowledge', { key, note: notes[key] ?? '' });
    setSaved((s) => ({ ...s, [key]: !!(notes[key] ?? '').trim() }));
  };
  const critical = checks.critical.length > 0;
  return (
    <Modal
      title="Before you export"
      onClose={onClose}
      width={680}
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          {critical ? (
            <button type="button" className="btn primary" onClick={() => onExport(true)} title="The document says on its first page that it is incomplete, and why">
              Export as an incomplete diagnostic report
            </button>
          ) : (
            <button type="button" className="btn primary" onClick={() => onExport(false)}>
              Export {FORMAT_NAMES[format] ?? format.toUpperCase()}
            </button>
          )}
        </>
      }
    >
      {critical && (
        <>
          <h3 className="previewhead">Must be fixed for a final export</h3>
          <ul className="checklist critical">
            {checks.critical.map((c) => (
              <li key={c.key}>{c.text}</li>
            ))}
          </ul>
          <p className="fieldhint">Fix these on the Output screen (Run again, or leave the result out of the report), or export now with the document labeled an incomplete diagnostic report.</p>
        </>
      )}
      {checks.warnings.length > 0 && (
        <>
          <h3 className="previewhead">Worth a look</h3>
          <ul className="checklist">
            {checks.warnings.map((w) => (
              <li key={w.key}>
                <span>{w.text}</span>
                <span className="acknote">
                  <input aria-label={`Note acknowledging: ${w.text}`} placeholder="Acknowledge with a note (optional)" value={notes[w.key] ?? ''} onChange={(e) => (setNotes((n) => ({ ...n, [w.key]: e.target.value })), setSaved((s) => ({ ...s, [w.key]: false })))} />
                  <button type="button" className="btn ghost" onClick={() => acknowledge(w.key)} disabled={saved[w.key] || !(notes[w.key] ?? '').trim()}>
                    {saved[w.key] ? 'Noted' : 'Keep note'}
                  </button>
                </span>
              </li>
            ))}
          </ul>
          <p className="fieldhint">Warnings don't stop an export. A note is kept with the project, so the next export shows it beside the warning.</p>
        </>
      )}
    </Modal>
  );
}
