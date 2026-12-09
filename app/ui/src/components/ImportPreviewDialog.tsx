// The import preview (SCR02, DAT-04): a text file, or cells pasted from the clipboard, shown before it is read. The
// first lines appear as they are in the file, beside the variables and first cases as they will be read. Encoding,
// delimiter, decimal and thousands marks, the names row, lines to leave out and how dates are read are detected and can
// be changed; the preview follows each change. Nothing is opened until Open.

import { useEffect, useRef, useState } from 'react';
import { call } from '../bridge';
import { Modal } from './Modal';

export interface TextOptions {
  encoding?: string;
  delimiter?: string;
  decimal?: string;
  thousands?: string;
  header?: boolean;
  skip?: number;
  dates?: string;
}

interface Preview {
  lines: string[];
  total_lines: number;
  settings: TextOptions;
  columns: { name: string; kind: string }[];
  rows: (string | null)[][];
  notes: string[];
  partial: boolean;
}

/** Where the text comes from: a file's bytes, or text pasted into the dialog. */
export type PreviewSource = { kind: 'file'; fileName: string; base64: string } | { kind: 'path'; fileName: string; path: string } | { kind: 'paste' };

const ENCODINGS: [string, string][] = [
  ['UTF-8', 'UTF-8 (most files)'],
  ['windows-1252', 'Windows-1252 (Western European)'],
  ['ISO-8859-1', 'ISO-8859-1 (Latin-1)'],
  ['ISO-8859-15', 'ISO-8859-15 (Latin-9)'],
  ['UTF-16LE', 'UTF-16, little-endian'],
  ['UTF-16BE', 'UTF-16, big-endian'],
  ['macintosh', 'Mac OS Roman'],
  ['windows-1250', 'Windows-1250 (Central European)'],
  ['windows-1251', 'Windows-1251 (Cyrillic)'],
  ['Shift_JIS', 'Shift JIS (Japanese)'],
  ['GBK', 'GBK (Simplified Chinese)'],
  ['Big5', 'Big5 (Traditional Chinese)'],
  ['EUC-KR', 'EUC-KR (Korean)'],
];
const DELIMITERS: [string, string][] = [
  [',', 'Comma ,'],
  [';', 'Semicolon ;'],
  ['tab', 'Tab'],
  ['|', 'Bar |'],
  ['space', 'Space'],
];
const MARKS: [string, string][] = [
  ['.', 'Point .'],
  [',', 'Comma ,'],
];
const THOUSANDS: [string, string][] = [
  ['', 'None'],
  [',', 'Comma ,'],
  ['.', 'Point .'],
  ['space', 'Space'],
  ["'", "Apostrophe '"],
];
const DATES: [string, string][] = [
  ['iso', 'ISO: 2026-01-05'],
  ['dmy', 'Day first: 05/01/2026'],
  ['mdy', 'Month first: 01/05/2026'],
  ['ymd', 'Year first: 2026/01/05'],
  ['none', 'Keep dates as text'],
];

export function ImportPreviewDialog({ source, onOpen, onClose }: { source: PreviewSource; onOpen: (text: string | null, options: TextOptions) => Promise<void>; onClose: () => void }) {
  // Only what the person changed is sent; the rest stays detected, so the engine reads the file as it would anyway.
  const [chosen, setChosen] = useState<TextOptions>({});
  const [text, setText] = useState('');
  const [preview, setPreview] = useState<Preview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const pasteRef = useRef<HTMLTextAreaElement>(null);
  const name = source.kind !== 'paste' ? source.fileName : text.split('\n')[0]?.includes('\t') ? 'Pasted data.tsv' : 'Pasted data.csv';

  useEffect(() => {
    if (source.kind === 'paste') pasteRef.current?.focus();
  }, [source.kind]);

  useEffect(() => {
    if (source.kind === 'paste' && !text.trim()) return setPreview(null);
    let live = true;
    const t = window.setTimeout(() => {
      const args =
        source.kind === 'file'
          ? { file_name: source.fileName, base64: source.base64, options: chosen }
          : source.kind === 'path'
            ? { file_name: source.fileName, path: source.path, options: chosen }
            : { file_name: name, text, options: chosen };
      call<Preview>('preview_text', args).then(
        (p) => live && (setPreview(p), setError(null)),
        (e: Error) => live && (setError(e.message), setPreview(null)),
      );
    }, 200);
    return () => {
      live = false;
      window.clearTimeout(t);
    };
  }, [source, text, chosen, name]);

  const shown = { ...preview?.settings, ...chosen };
  const set = (k: keyof TextOptions, v: string | number | boolean) => setChosen((c) => ({ ...c, [k]: v }));
  const open = async () => {
    setBusy(true);
    try {
      await onOpen(source.kind === 'paste' ? text : null, chosen);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const select = (label: string, key: keyof TextOptions, options: [string, string][]) => (
    <label className="field">
      <span>{label}</span>
      <select value={String(shown[key] ?? '')} onChange={(e) => set(key, e.target.value)}>
        {options.some(([v]) => v === String(shown[key] ?? '')) ? null : <option value={String(shown[key] ?? '')}>{String(shown[key] ?? '')}</option>}
        {options.map(([v, l]) => (
          <option key={v} value={v}>
            {l}
          </option>
        ))}
      </select>
    </label>
  );

  return (
    <Modal
      title={source.kind === 'paste' ? 'New dataset from the clipboard' : `Import ${source.fileName}`}
      onClose={onClose}
      width={900}
      footer={
        <>
          {Object.keys(chosen).length > 0 && (
            <button type="button" className="btn" onClick={() => setChosen({})}>
              Detect again
            </button>
          )}
          <span style={{ flex: 1 }} />
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn primary" disabled={busy || !preview || !preview.columns.length} onClick={open}>
            {busy ? 'Opening…' : 'Open'}
          </button>
        </>
      }
    >
      {source.kind === 'paste' && (
        <label className="field">
          <span>Paste the cells here (Ctrl+V), with the variable names in the first row</span>
          <textarea ref={pasteRef} className="pastebox" rows={5} value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} />
        </label>
      )}
      <div className="importopts" role="group" aria-label="How to read the text">
        {source.kind !== 'paste' && select('Encoding', 'encoding', ENCODINGS)}
        {select('Delimiter', 'delimiter', DELIMITERS)}
        {select('Decimal mark', 'decimal', MARKS)}
        {select('Between thousands', 'thousands', THOUSANDS)}
        {select('Dates', 'dates', DATES)}
        <label className="field">
          <span>Lines to leave out first</span>
          <input type="number" min={0} max={1000} value={shown.skip ?? 0} onChange={(e) => set('skip', Math.max(0, Math.floor(Number(e.target.value) || 0)))} style={{ width: 80 }} />
        </label>
        <label className="switch">
          <input type="checkbox" checked={shown.header !== false} onChange={(e) => set('header', e.target.checked)} />
          First row read holds the names
        </label>
      </div>
      {error && (
        <div className="errbox" role="alert">
          {error}
        </div>
      )}
      {preview && (
        <>
          {source.kind !== 'paste' && (
            <details className="rawlines" open>
              <summary>
                The file as it is ({preview.lines.length < preview.total_lines ? `first ${preview.lines.length} of ${preview.total_lines.toLocaleString()} lines` : `${preview.total_lines} lines`})
              </summary>
              <pre aria-label="The first lines of the file">
                {preview.lines.map((l, i) => (
                  <span key={i} className={i < (shown.skip ?? 0) ? 'skipped' : undefined}>
                    <span className="ln" aria-hidden="true">
                      {i + 1}
                    </span>
                    {l.replace(/\t/g, ' → ')}
                    {'\n'}
                  </span>
                ))}
              </pre>
            </details>
          )}
          <h3 className="previewhead">As it will be read{preview.partial ? ' (from the first 500 rows; a type can change once all of it is read)' : ''}</h3>
          <div className="previewtable">
            <table className="designtable">
              <caption className="sr-only">The variables and first cases as they will be read</caption>
              <thead>
                <tr>
                  {preview.columns.map((c, i) => (
                    <th key={i} scope="col">
                      {c.name}
                      <small>{c.kind}</small>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {preview.rows.map((r, i) => (
                  <tr key={i}>
                    {r.map((v, j) => (
                      <td key={j} className={v === null ? 'miss' : preview.columns[j]?.kind === 'number' ? 'num' : undefined}>
                        {v ?? ''}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {preview.notes.length > 0 && (
            <ul className="fieldhint">
              {preview.notes.map((n, i) => (
                <li key={i}>{n}</li>
              ))}
            </ul>
          )}
          <p className="fieldhint">
            {source.kind !== 'paste'
              ? 'The settings are kept with the import, so the R script reads the file the same way. Workbooks, .sav, .dta and other files open without this step.'
              : 'Pasted data have no file to open again; File › Export › Data keeps a copy.'}
          </p>
        </>
      )}
    </Modal>
  );
}
