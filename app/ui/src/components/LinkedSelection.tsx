// Linked selection (CHART-04, T7-10): drag a rectangle over a scatterplot, or type its ranges, to select those cases;
// every other chart in the output that can show them draws them in orange while the selection lasts. The selection can
// be saved as a 0/1 variable (Compute Variable, recorded like any step).

import { useState, type MouseEvent as ReactMouseEvent } from 'react';
import { call } from '../bridge';

export interface LinkedChart {
  id: number;
  index: number;
  svg: string;
  said: string;
}

export interface SelectionState {
  count: number;
  source?: number;
  condition?: string;
  charts: LinkedChart[];
  note?: string;
}

/** The data-to-pixel scale an engine chart writes into its SVG, for one axis. */
function scaleOf(svg: string, axis: 'x' | 'y'): [number, number, number, number] | null {
  const m = svg.match(new RegExp(`<!--scale:${axis} ([^ ]+) ([^ ]+) ([^ ]+) ([^ -]+)-->`));
  if (!m) return null;
  const v = m.slice(1).map(Number);
  return v.every(Number.isFinite) ? (v as [number, number, number, number]) : null;
}

const toData = (s: [number, number, number, number], px: number) => (s[3] === s[2] ? s[0] : s[0] + ((px - s[2]) / (s[3] - s[2])) * (s[1] - s[0]));

/** A scatterplot that can be brushed: a drag draws the rectangle, its release selects the cases inside. */
export function BrushableChart({ id, svg, onSelected }: { id: number; svg: string; onSelected: (s: SelectionState) => void }) {
  const [drag, setDrag] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  const [typing, setTyping] = useState(false);
  const [ranges, setRanges] = useState({ x0: '', x1: '', y0: '', y1: '' });
  const [error, setError] = useState<string | null>(null);
  const sx = scaleOf(svg, 'x');
  const sy = scaleOf(svg, 'y');
  const brush = async (x: [number, number], y: [number, number]) => {
    setError(null);
    try {
      onSelected(await call<SelectionState>('brush', { id, x, y }));
    } catch (e) {
      setError((e as Error).message);
    }
  };
  // Pixels in the SVG's own coordinates, whatever size it is shown at.
  const local = (e: ReactMouseEvent<HTMLDivElement>) => {
    const el = e.currentTarget.querySelector('svg');
    if (!el) return null;
    const box = el.getBoundingClientRect();
    const vb = el.viewBox.baseVal;
    return { x: ((e.clientX - box.left) / box.width) * vb.width, y: ((e.clientY - box.top) / box.height) * vb.height, box, vb };
  };
  const up = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (!drag || !sx || !sy) return setDrag(null);
    const p = local(e);
    setDrag(null);
    if (!p || Math.abs(p.x - drag.x0) < 3 || Math.abs(p.y - drag.y0) < 3) return;
    // Four significant digits: the condition stays readable, and it is what defines the selection.
    const r = (v: number) => Number(v.toPrecision(4));
    void brush([r(toData(sx, drag.x0)), r(toData(sx, p.x))], [r(toData(sy, drag.y0)), r(toData(sy, p.y))]);
  };
  if (!sx || !sy) return <div className="chartsvg" dangerouslySetInnerHTML={{ __html: svg }} />;
  return (
    <>
      <div
        className="chartsvg brushable"
        title="Drag a rectangle to select cases; they are shown in the other charts"
        onMouseDown={(e) => {
          const p = local(e);
          if (p && e.button === 0) setDrag({ x0: p.x, y0: p.y, x1: p.x, y1: p.y });
        }}
        onMouseMove={(e) => {
          if (!drag) return;
          const p = local(e);
          if (p) setDrag({ ...drag, x1: p.x, y1: p.y });
        }}
        onMouseUp={up}
        onMouseLeave={() => setDrag(null)}
        style={{ position: 'relative' }}
      >
        <div dangerouslySetInnerHTML={{ __html: svg }} />
        {drag && (
          <svg className="brushbox" viewBox="0 0 640 420" preserveAspectRatio="none" aria-hidden="true" style={{ position: 'absolute', inset: 0, width: '100%', height: '100%', pointerEvents: 'none' }}>
            <rect x={Math.min(drag.x0, drag.x1)} y={Math.min(drag.y0, drag.y1)} width={Math.abs(drag.x1 - drag.x0)} height={Math.abs(drag.y1 - drag.y0)} fill="rgba(213,94,0,0.12)" stroke="#D55E00" strokeDasharray="4 3" />
          </svg>
        )}
      </div>
      <button type="button" className="btn ghost small" onClick={() => setTyping(!typing)} aria-expanded={typing}>
        Select cases by range…
      </button>
      {typing && (
        <form
          className="importopts"
          onSubmit={(e) => {
            e.preventDefault();
            void brush([Number(ranges.x0), Number(ranges.x1)], [Number(ranges.y0), Number(ranges.y1)]);
          }}
        >
          {(['x0', 'x1', 'y0', 'y1'] as const).map((k) => (
            <label key={k} className="field">
              <span>{{ x0: 'Across, from', x1: 'Across, to', y0: 'Up, from', y1: 'Up, to' }[k]}</span>
              <input inputMode="decimal" value={ranges[k]} onChange={(e) => setRanges({ ...ranges, [k]: e.target.value })} style={{ width: 90 }} />
            </label>
          ))}
          <button type="submit" className="btn small">
            Select
          </button>
        </form>
      )}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </>
  );
}

/** The bar above the output while cases are selected. */
export function SelectionBar({ sel, onClear, onSaved }: { sel: SelectionState; onClear: () => void; onSaved: (msg: string) => void }) {
  const [name, setName] = useState('selected');
  const save = async () => {
    try {
      await call('compute_variable', { target: name.trim(), formula: `ifelse(${sel.condition}, 1, 0)`, label: `Selected in a chart (${sel.condition})` });
      onSaved(`Saved the selection as ${name.trim()}: 1 for the ${sel.count} cases selected, 0 for the rest, empty where a value is missing.`);
    } catch (e) {
      onSaved((e as Error).message);
    }
  };
  return (
    <div className="selectionbar" role="status" aria-live="polite">
      <span>
        <b>{sel.count}</b> case{sel.count === 1 ? '' : 's'} selected ({sel.condition}), shown in orange in the other charts.
      </span>
      <label className="field inline">
        <span className="sr">Variable name</span>
        <input value={name} onChange={(e) => setName(e.target.value)} style={{ width: 110 }} aria-label="Name of the variable to save the selection in" />
      </label>
      <button type="button" className="btn small" onClick={save} disabled={!name.trim()}>
        Save as a variable
      </button>
      <button type="button" className="btn small" onClick={onClear}>
        Clear the selection
      </button>
    </div>
  );
}
