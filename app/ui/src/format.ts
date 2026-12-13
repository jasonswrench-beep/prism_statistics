// Display formatting shared by the screens. It mirrors crates/prism-engine/src/apa.rs, so a number reads the same in
// a table here as in the exported report.

import type { ResultCell } from './types';

const MINUS = '−';

/** x with `decimals` decimals, rounded half away from zero on its shortest decimal form (as apa.rs `fixed`): 62.415 and
 * 70.765 both round up, though toFixed rounds the first down because its binary value lies just below the half. */
export function fixed(x: number, decimals: number): string {
  if (!Number.isFinite(x)) return String(x);
  // Thirteen significant digits first, as apa.rs: float noise (13.124999999999998) rounds as the value it stands for.
  const [m13, exp] = Math.abs(x).toExponential(12).split('e');
  const mant = m13.includes('.') ? m13.replace(/0+$/, '').replace(/\.$/, '') : m13;
  const digits = mant.replace('.', '').split('').map(Number);
  let point = Number(exp) + 1;
  while (point < 1) {
    digits.unshift(0);
    point += 1;
  }
  const keep = point + decimals;
  if (digits.length > keep) {
    const up = digits[keep] >= 5;
    digits.length = keep;
    if (up) {
      let i = keep;
      for (;;) {
        if (i === 0) {
          digits.unshift(1);
          point += 1;
          break;
        }
        i -= 1;
        if (digits[i] === 9) digits[i] = 0;
        else {
          digits[i] += 1;
          break;
        }
      }
    }
  }
  while (digits.length < point + decimals) digits.push(0);
  const int = digits.slice(0, point).join('').replace(/^0+(?=\d)/, '') || '0';
  const frac = digits.slice(point).join('');
  const body = decimals === 0 ? int : `${int}.${frac}`;
  return x < 0 && /[1-9]/.test(body) ? `-${body}` : body;
}

export function num(x: number, decimals: number): string {
  let s = fixed(x, decimals);
  if (/^-0(\.0+)?$/.test(s)) s = s.slice(1);
  return s.replace('-', MINUS);
}

/** A number with thousands separators from 1,000 up, as APA style writes them in tables: 118,109.63, −1,250.5. */
export function grouped(x: number, decimals: number): string {
  const s = num(x, decimals);
  const m = /^(\u2212?)(\d+)(\.\d+)?$/.exec(s);
  if (!m || m[2].length < 4) return s;
  return m[1] + m[2].replace(/\B(?=(\d{3})+(?!\d))/g, ',') + (m[3] ?? '');
}

export function pCell(p: number): string {
  if (p < 0.001) return '< .001';
  return num(p, 3).replace(/^0\./, '.');
}

export function cellText(c: ResultCell): string {
  switch (c.kind) {
    case 'text':
      return c.text;
    case 'number':
      return Number.isFinite(c.value) ? grouped(c.value, c.decimals) : '—';
    case 'bare':
      return Number.isFinite(c.value) ? num(c.value, c.decimals).replace(/^([-−]?)0\./, '$1.') : '—';
    case 'count':
      return grouped(c.value, 0);
    case 'p':
      return pCell(c.value);
    case 'empty':
      return '';
  }
}


/** Splits text with *italic* and <sub>subscript</sub> markers into runs. */
/** Marks the statistical symbols of plain text for italics (as *p*), where one stands before a comparison or its
 *  degrees of freedom: "p < .05", "t(28) = 2.1", "n = 40", "SD = 1.2". Text that already carries markers is left
 *  as it is. */
export function italicStats(text: string): string {
  if (text.includes('*')) return text;
  return text.replace(/(^|[\s([,;])(p|t|F|r|z|n|N|M|SD|d|U|W|H)(?=\s?[<=>≤≥]|\()/g, (_m, pre: string, sym: string) => `${pre}*${sym}*`);
}

/** Statistical symbols that APA sets in italics when they head a column; as export.rs `SYMBOLS`. */
const HEADING_SYMBOLS = new Set(['t', 'F', 'p', 'df', 'df1', 'df2', 'N', 'n', 'M', 'SD', 'SE', 'r', 'rho', 'B', 'U', 'V', 'H', 'z', 'R', 'R²', 'χ²']);

/** A column heading with its leading statistical symbol in italics ("p (two-sided)" → *p* (two-sided)), as the
 *  exports set it (export.rs `heading_runs`). */
export function headingRuns(h: string): { text: string; italic: boolean }[] {
  const first = h.split(/[ (]/)[0];
  if (!HEADING_SYMBOLS.has(first)) return [{ text: h, italic: false }];
  return h.length > first.length ? [{ text: first, italic: true }, { text: h.slice(first.length), italic: false }] : [{ text: first, italic: true }];
}

export function italicRuns(text: string): { text: string; italic: boolean; sub?: boolean }[] {
  return text
    .split(/(\*[^*]+\*|<sub>[^<]*<\/sub>)/)
    .filter(Boolean)
    .map((part) => {
      if (part.startsWith('<sub>')) return { text: part.slice(5, -6), italic: false, sub: true };
      if (part.startsWith('*') && part.endsWith('*') && part.length > 2) return { text: part.slice(1, -1), italic: true };
      return { text: part, italic: false };
    });
}

const SUBSCRIPTS: Record<string, string> = { a: 'ₐ', e: 'ₑ', h: 'ₕ', i: 'ᵢ', j: 'ⱼ', k: 'ₖ', l: 'ₗ', m: 'ₘ', n: 'ₙ', o: 'ₒ', p: 'ₚ', r: 'ᵣ', s: 'ₛ', t: 'ₜ', u: 'ᵤ', v: 'ᵥ', x: 'ₓ', '+': '₊', '-': '₋', '=': '₌', '(': '₍', ')': '₎', 0: '₀', 1: '₁', 2: '₂', 3: '₃', 4: '₄', 5: '₅', 6: '₆', 7: '₇', 8: '₈', 9: '₉' };

/** The paragraph as plain text, for the clipboard: subscripts in Unicode when every character has one (Mₜ, η²ₚ), as
 * plain letters when not (dz); as export.rs `plain_subscripts`, without the italic markers. */
export function plainText(text: string): string {
  return text.replace(/\*/g, '').replace(/<sub>([^<]*)<\/sub>/g, (_, s: string) => ([...s].every((c) => c in SUBSCRIPTS) ? [...s].map((c) => SUBSCRIPTS[c]).join('') : s));
}

/** Parses value labels written one per line as "1 = Urban". Returns an error message for the first bad line. */
export function parseValueLabels(text: string): { labels: { value: number; label: string }[]; error?: string } {
  const labels: { value: number; label: string }[] = [];
  const lines = text.split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i].trim();
    if (!line) continue;
    const m = /^(-?\d+(?:\.\d+)?)\s*[=:]\s*(.+)$/.exec(line);
    if (!m) return { labels, error: `Line ${i + 1} should look like "1 = Urban".` };
    const value = Number(m[1]);
    if (labels.some((l) => l.value === value)) return { labels, error: `Code ${m[1]} has two labels.` };
    labels.push({ value, label: m[2].trim() });
  }
  return { labels };
}

/** Parses missing-value codes written as "-99, 9". */
export function parseCodes(text: string): { codes: number[]; error?: string } {
  // A range ("90 to 99", "90-99", "90..99") can't be typed here; say so instead of "is not a number".
  if (/\d\s*(?:to|thru|through|\.\.|–)\s*-?\d|\d-\d/i.test(text)) return { codes: [], error: 'list each code, separated by commas (for example -9, 98, 99). A range of codes can only come from the data file.' };
  const parts = text.split(/[,;\s]+/).filter(Boolean);
  const codes: number[] = [];
  for (const p of parts) {
    const v = Number(p);
    if (!Number.isFinite(v)) return { codes, error: `"${p}" is not a number.` };
    if (!codes.includes(v)) codes.push(v);
  }
  return { codes };
}

/** A file's name without its folders, for messages: "study.pstat" from a full path. Messages and the recovery window show
 * this, so the account name in a user folder's path is not put on screen (or in screenshots). */
export function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** A setting's text with the account's name in any path put as dots (also as JSON writes a path), to show but not to use. */
export function maskAccount(text: string): string {
  return text.replace(/((?:[A-Za-z]:(?:\\{1,2}|\/)Users|\/home|\/Users)(?:\\{1,2}|\/))[^\\/"\n]+/gi, '$1•••');
}

/** A folder with the account's own folder (C:\Users\name, /home/name) put as "your user folder", so the account name isn't shown.
 * A Windows path (one with a drive letter) gets backslashes throughout, so a folder joined from mixed parts reads as one. */
export function withoutAccount(path: string): string {
  const native = /^[A-Za-z]:/.test(path) ? path.replace(/\//g, '\\') : path;
  return maskAccount(native.replace(/^(?:[A-Za-z]:[\\/]Users|\/home|\/Users)[\\/][^\\/]+(?=[\\/]|$)/i, 'your user folder'));
}

/** A path per line from the browser's text box; blank lines left out. */
export function pathsFrom(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((l) => l.trim().replace(/^"(.*)"$/, '$1'))
    .filter(Boolean);
}
