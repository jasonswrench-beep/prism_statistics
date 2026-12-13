// The shapes the engine sends back (crates/prism-api and crates/prism-engine/src/result.rs).

export type Measure = 'nominal' | 'ordinal' | 'scale';

export interface ValueLabel {
  value: number;
  label: string;
}

export interface VariableInfo {
  id: number;
  name: string;
  label: string;
  measure: Measure;
  type: 'numeric' | 'text';
  /** A numeric variable that holds dates or times, shown as 2026-01-05, 2026-01-05T14:30:00 or 14:30:00. */
  date?: 'date' | 'date_time' | 'time' | null;
  value_labels: ValueLabel[];
  missing_values: number[];
  /** Inclusive ranges of missing codes, from files that declare them (shown, not yet editable). */
  missing_ranges?: [number, number][];
  empty: number;
  /** What the variable is for (DAT-02): a hint that can fill dialogs, never a model imposed. */
  role?: Role | null;
  /** The unit of measurement, such as cm or minutes. */
  units?: string;
  notes?: string;
}

export type Role = 'outcome' | 'predictor' | 'factor' | 'id' | 'weight' | 'cluster' | 'time' | 'unused';
export const ROLES: [Role, string][] = [
  ['outcome', 'Outcome'],
  ['predictor', 'Predictor'],
  ['factor', 'Factor (groups)'],
  ['id', 'ID'],
  ['weight', 'Weight'],
  ['cluster', 'Cluster'],
  ['time', 'Time'],
  ['unused', 'Unused'],
];

/** Opening a project saved by another version (ARCH-04). */
export interface Migration {
  saved_by: string;
  now: string;
  newer_format: boolean;
  read_only: boolean;
  unknown: string[];
  out_of_date: string[];
  notes: string[];
}

export interface DatasetInfo {
  name: string;
  rows: number;
  variables: VariableInfo[];
}

export interface ImportReport {
  rows: number;
  variables: number;
  renamed: [string, string][];
  short_rows: number;
  skipped_blank_rows: number;
  sheet: string | null;
  other_sheets: string[];
  notes: string[];
}

/** What opening a file that follows a known profile offers (an OpenAssess results file, for one). */
export interface ProfileOffer {
  about: string;
  suggestions: { dialog: string; label: string; args: Record<string, unknown> }[];
}

export interface ProjectState {
  path: string | null;
  name: string | null;
  dirty: boolean;
  /** Saved in a newer project format, so open read-only: the version that saved it (ARCH-04). */
  read_only?: string | null;
  has_data: boolean;
  extension: string;
  /** What Edit › Undo and Redo would do now, by name, or null. */
  undo?: string | null;
  redo?: string | null;
  /** The submitted project's file name while a copy of it is open for review (File › Open for Review). */
  review?: string | null;
  /** The analysis commands an assignment in the project allows, when it limits them (TEACH-05). */
  allowed?: string[] | null;
  /** The title of the assignment in the project. */
  assignment?: string | null;
}

/** A Data View cell: a number, text, empty (null), or a user-missing code. */
export type CellValue = number | string | null | { missing: number; text?: string };

export interface RowsPage {
  start: number;
  rows: CellValue[][];
}

export interface GroupCode {
  code: number;
  label: string | null;
  count: number;
  /** The code counts days or seconds; the label is the date. */
  date?: boolean;
}

export type ResultCell =
  | { kind: 'text'; text: string }
  | { kind: 'number'; value: number; decimals: number }
  /** A proportion, written without a leading zero (APA). */
  | { kind: 'bare'; value: number; decimals: number }
  | { kind: 'count'; value: number }
  | { kind: 'p'; value: number }
  | { kind: 'empty' };

export interface ResultTable {
  id: string;
  title: string;
  columns: string[];
  rows: ResultCell[][];
  footnotes: string[];
}

export type DiagnosticState = 'no_concern_detected' | 'review_needed' | 'unsupported_condition' | 'not_assessed';

export interface Diagnostic {
  id: string;
  title: string;
  state: DiagnosticState;
  message: string;
}

export interface ResultBundle {
  method_id: string;
  method_version: number;
  title: string;
  settings: unknown;
  status: { state: 'ok' } | { state: 'failed'; reason: string };
  cases: { total: number; analyzed: number; excluded: { reason: string; count: number }[]; by_variable?: boolean };
  tables: ResultTable[];
  diagnostics: Diagnostic[];
  method_note: string;
  fields: Record<string, number | string>;
  /** Figures from Graphs (SVG drawn by the engine, with alternative text). */
  charts?: { id: string; title: string; alt: string; svg: string }[];
}

export interface OutputItem {
  /** Its place in the analysis plan, its testing families, whether it is a sensitivity analysis. */
  notes?: string[];
  id: number;
  operation: number;
  bundle: ResultBundle;
  paragraph: string | null;
  stale: boolean;
  ai?: AiDraft | null;
  /** The data it was made from, in words ("data version 2, after Recode"); null for a result stored before data versions were kept. */
  made_from?: string | null;
  /** The command and arguments that made the result (to reopen its dialog with the same settings). */
  command: string;
  args: Record<string, unknown>;
}

export interface AiCheck {
  id: string;
  title: string;
  state: 'pass' | 'flag' | 'fail';
  message: string;
}

export interface AiDraft {
  text: string;
  raw: string;
  model: string;
  model_sha256: string;
  checks: AiCheck[];
  status: 'draft' | 'reviewed' | 'edited';
  seconds: number;
}

export interface AiStatus {
  enabled: boolean;
  installed: boolean;
  model: string;
  license: string;
  size: number;
  folder: string;
  downloading: boolean;
  done: number;
  total: number;
  error: string | null;
}

export interface TTestSpec {
  test_variables: string[];
  grouping_variable: string;
  groups: [number, number];
  estimator: 'welch' | 'student';
  level: number;
  alternative?: 'two_sided' | 'greater' | 'less';
  bayes?: boolean;
  /** Bounds for an equivalence test (TOST), in the variable's units. */
  equivalence?: [number, number] | null;
}
