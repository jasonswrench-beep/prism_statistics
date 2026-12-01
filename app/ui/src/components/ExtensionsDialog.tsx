// Tools › Extensions (T7-09): extensions are a dialog and an R code template, run through the R bridge, so their results
// are marked "computed outside PrismStatistics". Those in the reviewed catalog are marked reviewed; a file that differs
// from the catalog's by a single byte is not.

import { useEffect, useState } from 'react';
import type { AnalysisDef, OptionDef, RoleDef } from '../analyses';
import { call } from '../bridge';
import type { DatasetInfo, OutputItem } from '../types';
import { AnalysisDialog } from './AnalysisDialog';
import { Modal } from './Modal';

interface ExtRole {
  key: string;
  label: string;
  kind: 'one' | 'many';
  accepts: 'numeric' | 'any';
  optional?: boolean;
}

interface ExtOption {
  key: string;
  label: string;
  type: 'number' | 'text' | 'toggle' | 'choice';
  default?: unknown;
  choices?: string[];
}

interface Extension {
  id: string;
  name: string;
  version: string;
  author: string;
  license: string;
  description: string;
  packages: string[];
  roles: ExtRole[];
  options: ExtOption[];
}

interface Listed {
  extension: Extension;
  reviewed: boolean;
  sha256: string;
}

/** The extension as an analysis dialog: its roles and options, sent to extension_run. */
function defOf(e: Extension, reviewed: boolean): AnalysisDef {
  const roles: RoleDef[] = e.roles.map((r) => ({ key: r.key, label: r.label, kind: r.kind, accepts: r.accepts, optional: r.optional }));
  const options: OptionDef[] = e.options.map((o): OptionDef => {
    if (o.type === 'toggle') return { key: o.key, label: o.label, type: 'toggle', default: o.default === true };
    if (o.type === 'choice') return { key: o.key, label: o.label, type: 'radio', choices: (o.choices ?? []).map((c) => ({ value: c, label: c })), default: String(o.default ?? o.choices?.[0] ?? '') };
    return { key: o.key, label: o.label, type: o.type === 'number' ? 'number' : 'text', default: o.default == null ? '' : String(o.default) };
  });
  return {
    id: `ext:${e.id}`,
    command: 'extension_run',
    title: `${e.name}${reviewed ? '' : ' (not reviewed)'}`,
    roles,
    options,
    build: (c) => ({
      id: e.id,
      roles: Object.fromEntries(e.roles.map((r) => [r.key, r.kind === 'one' ? (c.roles[r.key]?.[0] ?? null) : (c.roles[r.key] ?? [])])),
      options: Object.fromEntries(e.options.map((o) => [o.key, o.type === 'number' ? Number(c.options[o.key]) : c.options[o.key]])),
    }),
  };
}

export function ExtensionsDialog({ dataset, onClose, onDone }: { dataset: DatasetInfo | null; onClose: () => void; onDone: (items: OutputItem[]) => void }) {
  const [list, setList] = useState<Listed[] | null>(null);
  const [open, setOpen] = useState<Listed | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const load = () => call<Listed[]>('extensions_list', {}).then(setList, (e: Error) => setError(e.message));
  useEffect(() => {
    void load();
  }, []);
  const install = async (file: File) => {
    setError(null);
    try {
      const r = await call<Listed>('extension_install', { text: await file.text() });
      setSaid(`Installed ${r.extension.name} ${r.extension.version}${r.reviewed ? ', reviewed' : ': not in the reviewed catalog. Read its code before you run it.'}`);
      await load();
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const remove = async (id: string) => {
    await call('extension_remove', { id }).catch(() => undefined);
    await load();
  };
  if (open && dataset) {
    return <AnalysisDialog def={defOf(open.extension, open.reviewed)} dataset={dataset} onClose={() => setOpen(null)} onDone={onDone} />;
  }
  return (
    <Modal
      title="Extensions"
      onClose={onClose}
      width={720}
      footer={
        <>
          <label className="btn">
            Install from a file…
            <input type="file" accept=".prismext,application/json" className="sr" onChange={(e) => e.target.files?.[0] && install(e.target.files[0])} />
          </label>
          <button type="button" className="btn primary" onClick={onClose}>
            Close
          </button>
        </>
      }
    >
      <p className="fieldhint" style={{ marginTop: 0 }}>
        An extension adds a dialog whose analysis is R code, run by the R on this computer through Tools › Run R Code’s bridge: its results are marked computed outside PrismStatistics. <b>Reviewed</b> extensions are in PrismStatistics’s catalog, read and tested by the maintainer, and match it byte for byte; any other is <b>not reviewed</b>: read its code first, since it runs with your permissions.
      </p>
      {list?.map((x) => (
        <section key={x.extension.id} className="planview">
          <h3 style={{ margin: '8px 0 2px', fontSize: 15 }}>
            {x.extension.name} <span className="fieldhint">{x.extension.version}</span> {x.reviewed ? <span className="pill ok">Reviewed</span> : <span className="pill warn">Not reviewed</span>}
          </h3>
          <p style={{ margin: '2px 0' }}>{x.extension.description}</p>
          <p className="fieldhint" style={{ margin: '2px 0' }}>
            {x.extension.author ? `By ${x.extension.author}. ` : ''}
            {x.extension.packages.length ? `Needs the R packages ${x.extension.packages.join(', ')}. ` : 'Base R only. '}SHA-256 {x.sha256.slice(0, 16)}…
          </p>
          <p style={{ margin: '4px 0' }}>
            <button type="button" className="btn small" onClick={() => setOpen(x)} disabled={!dataset}>
              Open…
            </button>{' '}
            {!x.reviewed && (
              <button type="button" className="btn small ghost" onClick={() => remove(x.extension.id)}>
                Remove
              </button>
            )}
          </p>
        </section>
      ))}
      {said && (
        <p className="fieldhint" role="status">
          {said}
        </p>
      )}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}
