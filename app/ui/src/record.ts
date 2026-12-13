// The process record's shape and the rule for hiding template paragraphs (components/RecordView.tsx).

export interface RecordEntry {
  seq: number;
  kind: string;
  text: string;
  by: 'student' | 'instructor' | 'program';
  at?: string;
  result?: number;
  result_title?: string | null;
  /** An R run's code. */
  code?: string;
  revised?: string;
  results?: { id: number; title: string }[];
  answers?: { ask: string; answer: string }[];
  rules?: string;
  ending?: string;
}

export interface RecordState {
  entries: RecordEntry[];
  hide_generated: boolean;
  /** Interpretation practice set by an instructor with a passphrase: a student can't switch it off. */
  locked?: boolean;
  interpreted: number[];
}

/** What each kind of entry is called. */
export const KIND_WORDS: Record<string, string> = {
  question: 'Research question',
  prediction: 'Prediction',
  reason: 'Why this analysis',
  diagnostics: 'Review of the checks',
  interpretation: 'Interpretation',
  reflection: 'Reflection',
  comment: 'Comment',
  guidance: 'Help me choose',
};

/** The results whose template paragraph stays hidden: all not yet interpreted, when the record asks for it. */
export function hiddenParagraphs(record: RecordState | null, results: { id: number }[]): Set<number> {
  if (!record?.hide_generated) return new Set();
  return new Set(results.map((r) => r.id).filter((id) => !record.interpreted.includes(id)));
}
