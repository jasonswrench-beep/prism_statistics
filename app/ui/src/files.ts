// Choosing where projects live. Inside the desktop window this uses the system's open and save dialogs; in a browser
// (the test server) it returns null and the caller asks for a path in a plain dialog instead.

import { inTauri } from './bridge';

export const PROJECT_EXT = 'pstat';

export async function chooseProjectToOpen(): Promise<string | null | undefined> {
  if (!inTauri()) return undefined;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({ multiple: false, directory: false, filters: [{ name: 'PrismStatistics project', extensions: [PROJECT_EXT] }] });
  return typeof picked === 'string' ? picked : null;
}

/** The data files File › Open Data offers. */
export const DATA_EXTENSIONS = ['csv', 'tsv', 'txt', 'xlsx', 'xlsm', 'sav', 'zsav', 'dta', 'sas7bdat', 'jasp', 'json'];

/** The data file to open, by its path, so the engine can find what sits beside it (a Prism Codebook dictionary, a
 * .sas7bcat catalog). undefined in a browser, where a file input chooses the file instead. */
export async function chooseDataToOpen(): Promise<string | null | undefined> {
  if (!inTauri()) return undefined;
  const { open } = await import('@tauri-apps/plugin-dialog');
  // A project chosen here opens as a project (File › Open project), since people look for it under Open data too.
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [
      { name: 'Data files and projects', extensions: [...DATA_EXTENSIONS, PROJECT_EXT] },
      { name: 'Data files', extensions: DATA_EXTENSIONS },
      { name: 'PrismStatistics project', extensions: [PROJECT_EXT] },
    ],
  });
  return typeof picked === 'string' ? picked : null;
}

export async function chooseProjectToSave(suggested: string): Promise<string | null | undefined> {
  if (!inTauri()) return undefined;
  const { save } = await import('@tauri-apps/plugin-dialog');
  const picked = await save({ defaultPath: `${suggested}.${PROJECT_EXT}`, filters: [{ name: 'PrismStatistics project', extensions: [PROJECT_EXT] }] });
  return picked ?? null;
}

/** Where to save an export. undefined in a browser, where the file is downloaded instead. */
export type ExportFormat = 'docx' | 'html' | 'pdf' | 'r' | 'md' | 'tex' | 'slides';

export async function chooseExportPath(format: ExportFormat, suggested: string): Promise<string | null | undefined> {
  if (!inTauri()) return undefined;
  const { save } = await import('@tauri-apps/plugin-dialog');
  const name = { docx: 'Document (.docx)', pdf: 'PDF (tagged, accessible)', r: 'R script', html: 'Web page', md: 'Markdown with its figures (zip)', tex: 'LaTeX with its figures (zip)', slides: 'Slides (web page)' }[format];
  const ext = format === 'r' ? 'R' : format === 'md' || format === 'tex' ? 'zip' : format === 'slides' ? 'html' : format;
  const picked = await save({ defaultPath: `${suggested}.${ext}`, filters: [{ name, extensions: [ext] }] });
  return picked ?? null;
}

/** Where to save the dataset itself (File › Export › Data). undefined in a browser, where the file is downloaded. */
export async function chooseDataPath(ext: 'csv' | 'tsv' | 'sav' | 'dta' | 'xlsx' | 'zip', suggested: string): Promise<string | null | undefined> {
  if (!inTauri()) return undefined;
  const { save } = await import('@tauri-apps/plugin-dialog');
  const name = { csv: 'CSV data', tsv: 'Tab-separated data', sav: 'SAV data file', dta: 'DTA data file', xlsx: 'Workbook', zip: 'Zip archive' }[ext];
  const picked = await save({ defaultPath: `${suggested.replace(/[^A-Za-z0-9 \-_]+/g, ' ').replace(/\s+/g, ' ').trim() || 'data'}.${ext}`, filters: [{ name, extensions: [ext] }] });
  return picked ?? null;
}

/** Where to save one figure or table. undefined in a browser, where the file is downloaded instead. */
export async function chooseItemPath(ext: 'png' | 'svg' | 'csv', suggested: string): Promise<string | null | undefined> {
  if (!inTauri()) return undefined;
  const { save } = await import('@tauri-apps/plugin-dialog');
  const name = ext === 'png' ? 'PNG image' : ext === 'svg' ? 'SVG image' : 'CSV table';
  const picked = await save({ defaultPath: `${suggested.replace(/[^A-Za-z0-9 \-]+/g, ' ').replace(/\s+/g, ' ').trim()}.${ext}`, filters: [{ name, extensions: [ext] }] });
  return picked ?? null;
}

/** Hands bytes to the browser as a download (test server only). */
export function download(fileName: string, base64: string, type: string) {
  const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
  const url = URL.createObjectURL(new Blob([bytes], { type }));
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** Reads a chosen file as base64 for the engine. */
export async function fileToBase64(file: File): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  return btoa(binary);
}
