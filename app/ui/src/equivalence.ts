// The equivalence test (TOST) bounds of the t tests, from two text boxes.

/** The bounds as numbers, null when both are empty, or 'bad' when they can't be used. */
export function equivalenceBounds(lo: string, hi: string): [number, number] | null | 'bad' {
  if (!lo.trim() && !hi.trim()) return null;
  const a = Number(lo.replace('−', '-'));
  const b = Number(hi.replace('−', '-'));
  if (!lo.trim() || !hi.trim() || !Number.isFinite(a) || !Number.isFinite(b) || a >= b) return 'bad';
  return [a, b];
}
