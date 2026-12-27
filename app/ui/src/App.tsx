// The workspace: title bar, classic menu bar, toolbar, left rail, document tabs (Data, Output) and the context bar.
// Layout and look follow the approved mockup and the shared Prism style (D02, D13).

import { fileName } from './format';
import { useCallback, useEffect, useRef, useState } from 'react';
import { call, inTauri } from './bridge';
import { openApp, otherApps, PRISM_APPS, type OtherPrismApp } from './prismapps';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { DataView, type FindRequest } from './components/DataView';
import { SettingsDialog } from './components/SettingsDialog';
import { ExamplesDialog } from './components/ExamplesDialog';
import { ConvertDialog } from './components/ConvertDialog';
import { RecordView, hiddenParagraphs, type RecordState } from './components/RecordView';
import { UpdatesDialog } from './components/UpdatesDialog';
import { getSettings, onSettings, saveSettings } from './settings';
import { dailyCheckDue } from './updates';
import { AnalysisDialog } from './components/AnalysisDialog';
import { SemBuilder } from './components/SemBuilder';
import { CfaDialog } from './components/CfaDialog';
import { DesignDialog } from './components/DesignDialog';
import { DataHealthDialog } from './components/DataHealthDialog';
import { JobProgress } from './components/JobProgress';
import { ChooserPanel } from './components/ChooserPanel';
import { HelpContext, HelpDialog } from './components/HelpDialog';
import { helpFor } from './help';
import { RecoveryDialog, type RecoveryCopy } from './components/RecoveryDialog';
import { AddCasesDialog, AddVariablesDialog, AggregateDialog, RestructureDialog } from './components/DataToolDialogs';
import { AiSettingsDialog } from './components/AiWriter';
import { AssistantDialog } from './components/AssistantDialog';
import { PowerDialog } from './components/PowerDialog';
import { ScriptView } from './components/ScriptView';
import { ReportView } from './components/ReportView';
import { DescribeDialog, type DescribeKind } from './components/DescribeDialog';
import { Icon } from './components/Icon';
import { MenuBar, type Menu, type MenuEntry } from './components/MenuBar';
import { ProcedureSearch } from './components/ProcedureSearch';
import { ImportPreviewDialog, type PreviewSource, type TextOptions } from './components/ImportPreviewDialog';
import { ExportCheckDialog, type Checks } from './components/ExportCheckDialog';
import { SupportDialog } from './components/SupportDialog';
import { ImputeDialog } from './components/ImputeDialog';
import { AssignmentDialog, commandOf, PracticeDialog, SimulationDialog } from './components/TeachingDialogs';
import { DisclosureDialog } from './components/DisclosureDialog';
import { AdvisoriesDialog } from './components/AdvisoriesDialog';
import { RCodeDialog } from './components/RCodeDialog';
import { ExtensionsDialog } from './components/ExtensionsDialog';
import { focusResult, OutputView } from './components/OutputView';
import { TTestDialog } from './components/TTestDialog';
import { ComputeDialog, RecodeDialog, ScaleDialog } from './components/TransformDialogs';
import { DateDialog, RankDialog, ReverseDialog, SortDialog, StandardizeDialog } from './components/MoreTransforms';
import { DataSettingsDialog, settingChips, type DataSettings } from './components/DataSettingsDialog';
import { VariableView } from './components/VariableView';
import logo from './assets/PrismStatistics.svg';
import { SharedSheetDialog, Modal, PathDialog, SheetDialog, UnsavedDialog } from './components/Modal';
import { chooseDataPath, chooseDataToOpen, chooseExportPath, type ExportFormat, chooseProjectToOpen, chooseProjectToSave, download, fileToBase64, PROJECT_EXT } from './files';
import { ANALYSES, dialogFor, restore } from './analyses';
import type { AiStatus, DatasetInfo, ImportReport, Migration, OutputItem, ProfileOffer, ProjectState, TTestSpec } from './types';

/** Text files are shown in the import preview before they are read (SCR02). */
const isTextFile = (name: string) => !/\.[^.]+$/.test(name) || /\.(csv|tsv|tab|txt|dat|data)$/i.test(name);

type OpenDataReply = { choose_sheet: string[] } | { report: ImportReport; dataset: DatasetInfo; state: ProjectState };

type Screen = 'home' | 'data' | 'output' | 'report' | 'script' | 'record';
type DataTab = 'data' | 'variables';

/** Who saved a project: a version number is PrismStatistics', anything else names the program that wrote it. */
function savedBy(v: string | null | undefined): string {
  const t = (v ?? '').trim();
  if (!t) return 'another program';
  return /^\d/.test(t) ? `PrismStatistics ${t}` : t;
}

export function App() {
  const [dataset, setDataset] = useState<DatasetInfo | null>(null);
  const [cases, setCases] = useState<DataSettings>({});
  // Select, split and weight settings belong to the open project; read them whenever the data change.
  useEffect(() => {
    if (!dataset) return setCases({});
    call<DataSettings>('data_settings').then(setCases, () => setCases({}));
  }, [dataset]);
  // With Select Cases on, the status bar shows how many cases the analyses use (PS-12).
  const [kept, setKept] = useState<number | null>(null);
  useEffect(() => {
    if (!dataset || !cases.filter) return setKept(null);
    call<{ selected: number }>('selected_cases', {}).then((r) => setKept(r.selected), () => setKept(null));
  }, [dataset, cases.filter]);
  const [project, setProject] = useState<ProjectState | null>(null);
  // The welcome screen opens first unless the person turned it off (FAM-01).
  const [screen, setScreen] = useState<Screen>(() => (getSettings().showWelcome ? 'home' : 'data'));
  const [showWelcome, setShowWelcome] = useState(() => getSettings().showWelcome);
  // A new dataset opens Data View ready for typing.
  const [entering, setEntering] = useState(false);
  // The import preview: a text file or the clipboard, before it is read (SCR02).
  const [importing, setImporting] = useState<PreviewSource | null>(null);
  const [dataTab, setDataTab] = useState<DataTab>('data');
  const [output, setOutput] = useState<OutputItem[]>([]);
  const [dialog, setDialog] = useState<string | null>(null);
  // What a file from another program (a known .pstat profile) suggests running, shown above the data until dismissed.
  const [offer, setOffer] = useState<ProfileOffer | null>(null);
  const [recovery, setRecovery] = useState<RecoveryCopy[]>([]);
  // The help viewer: undefined when closed, else the page to start on (null for the first chapter).
  const [help, setHelp] = useState<string | null | undefined>(undefined);
  // Help me choose, docked on the right.
  const [choosing, setChoosing] = useState(false);
  // Analyze › Find a Procedure (Ctrl+K) focuses the search box in the toolbar.
  const [findProc, setFindProc] = useState(0);
  // Edit › Find and Go to, passed to Data View.
  const [findReq, setFindReq] = useState<FindRequest | null>(null);
  // Tools › Settings: the text size applies to the whole window at once.
  const [textSize, setTextSize] = useState(() => getSettings().textSize);
  useEffect(() => onSettings((s) => setTextSize(s.textSize)), []);
  useEffect(() => {
    (document.body.style as CSSStyleDeclaration & { zoom: string }).zoom = textSize === 100 ? '' : String(textSize / 100);
  }, [textSize]);
  // The arguments of a result being reopened from its heading (Settings…); cleared whenever the dialog closes.
  const [initialArgs, setInitialArgs] = useState<Record<string, unknown> | null>(null);
  useEffect(() => {
    if (!dialog) setInitialArgs(null);
  }, [dialog]);
  // The script the Paste buttons write to (Script screen).
  const [script, setScript] = useState('');
  const paste = (command: string, args: unknown, note?: string) => {
    setScript((s) => `${s.replace(/\n*$/, s ? '\n' : '')}${note ? `# ${note}\n` : ''}${command} ${JSON.stringify(args)}\n`);
    setDialog(null);
    say('Pasted into the script (Script, on the left). Nothing was run.');
  };
  // The result a dialog was opened from with Settings…: running the dialog replaces it (Duplicate keeps a copy first).
  const reopenedFrom = useRef<number | null>(null);
  useEffect(() => {
    if (!dialog) reopenedFrom.current = null;
  }, [dialog]);
  const reopen = (it: OutputItem) => {
    const id = dialogFor(it.command, it.args ?? {});
    if (!(id === 'ttest' || id === 'frequencies' || id === 'descriptives' || id === 'power' || ANALYSES[id])) return;
    setInitialArgs(it.args ?? {});
    setDialog(id);
    reopenedFrom.current = it.id;
  };
  /** A dialog's Run finished: its results join the output, or take the place of the result it was reopened from. */
  // Each analysis dialog's last run this session, so reopening it from the menu starts from those settings, the same
  // way for every dialog (PS-129). Reset in the dialog goes back to the defaults; the next run is remembered.
  const lastArgs = useRef<Record<string, Record<string, unknown>>>({});
  const openAnalysis = (id: string) => {
    setInitialArgs(ANALYSES[id] && lastArgs.current[id] ? lastArgs.current[id] : null);
    setDialog(id);
  };
  const finished = async (items: OutputItem[]) => {
    for (const it of items) {
      const id = dialogFor(it.command, it.args ?? {});
      if (ANALYSES[id] && it.args) lastArgs.current[id] = it.args as Record<string, unknown>;
    }
    const old = reopenedFrom.current;
    reopenedFrom.current = null;
    if (old !== null && items.length) {
      try {
        setOutput(await call<OutputItem[]>('replace_results', { old, new: items.map((i) => i.id) }));
      } catch {
        setOutput((o) => [...o, ...items]);
      }
    } else {
      setOutput((o) => [...o, ...items]);
    }
    focusResult(items);
    setDialog(null);
    setScreen('output');
    refresh();
  };
  const [sheetChoice, setSheetChoice] = useState<{ fileName: string; sheets: string[]; pick: (sheet: string) => void } | null>(null);
  const [sheetLinkOpen, setSheetLinkOpen] = useState(false);
  const [ai, setAi] = useState<AiStatus | null>(null);
  useEffect(() => {
    call<AiStatus>('ai_status').then(setAi).catch(() => undefined);
  }, []);
  const [pathPrompt, setPathPrompt] = useState<{ mode: 'open' | 'save'; resolve: (p: string | null) => void } | null>(null);
  const [unsaved, setUnsaved] = useState<{ resolve: (go: boolean) => void } | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  const [prismApps, setPrismApps] = useState<OtherPrismApp[]>([]);
  useEffect(() => void otherApps().then(setPrismApps), []);
  const say = useCallback((msg: string, ms = 3600) => {
    setToast(msg);
    window.setTimeout(() => setToast((t) => (t === msg ? null : t)), ms);
  }, []);

  /** Brings the title bar and the output's out-of-date marks up to date after a change. */
  const [record, setRecord] = useState<RecordState | null>(null);
  const refresh = useCallback(async () => {
    setProject(await call<ProjectState>('project_state'));
    setOutput(await call<OutputItem[]>('results'));
    setRecord(await call<RecordState>('record_get').catch(() => null));
  }, []);
  // The record follows every change of project, data and output.
  useEffect(() => {
    call<RecordState>('record_get').then(setRecord, () => setRecord(null));
  }, [project, output]);

  /** After a Transform change: the new variables, the title bar, and the out-of-date marks. */
  const dataChanged = async (message: string) => {
    setDataset(await call<DatasetInfo>('dataset'));
    await refresh();
    say(message);
  };

  /** In a browser there is no file dialog, so ask for a path. */
  const askPath = (mode: 'open' | 'save') => new Promise<string | null>((resolve) => setPathPrompt({ mode, resolve }));

  const saveProject = async (as: boolean): Promise<boolean> => {
    try {
      let path: string | null | undefined = as ? undefined : project?.path ?? undefined;
      if (!path) {
        const suggested = project?.name ?? dataset?.name ?? 'Untitled';
        path = await chooseProjectToSave(suggested);
        if (path === undefined) path = await askPath('save');
        if (!path) return false;
      }
      const state = await call<ProjectState>('save_project', { path });
      setProject(state);
      say(`Saved ${state.path ? fileName(state.path) : 'the project'}.`);
      return true;
    } catch (e) {
      setError((e as Error).message);
      return false;
    }
  };

  /** Before replacing the open project: offer to save unsaved changes. Resolves false if the user cancels. */
  const okToReplace = async (): Promise<boolean> => {
    if (!project?.dirty) return true;
    const choice = await new Promise<boolean | 'save'>((resolve) => setUnsaved({ resolve: (go) => resolve(go) }));
    if (choice === 'save') return saveProject(false);
    return choice;
  };

  /** File › Open Example Data: a built-in teaching dataset, as new unsaved data. */
  const openExample = async (id: string, blank = false) => {
    if (!(await okToReplace())) return;
    try {
      setError(null);
      setDialog(null);
      setHelp(undefined);
      const r = await call<Exclude<OpenDataReply, { choose_sheet: string[] }>>('open_example', { id, blank });
      opened(r, r.dataset.name);
      // A blank template has no cases yet, so it opens ready for typing, as a new dataset does.
      if (blank) {
        setEntering(true);
        say(`Opened the blank template of ${r.dataset.name}: ${r.dataset.variables.length} variables and no cases. Type each case in a row.`);
      }
    } catch (e) {
      setError((e as Error).message);
    }
  };

  const openFile = async () => {
    if (!(await okToReplace())) return;
    // In the window the file is chosen by its path, so a Prism Codebook dictionary or a .sas7bcat catalog beside it is
    // found; in a browser (the test server) a file input chooses it.
    const path = await chooseDataToOpen();
    if (path === undefined) fileRef.current?.click();
    else if (path && path.toLowerCase().endsWith(`.${PROJECT_EXT}`)) await openProject(path);
    else if (path) await loadPath(path);
  };

  /** File › Open for Review: a copy of a submitted project, which saving never replaces. */
  const openForReview = async () => {
    if (!(await okToReplace())) return;
    let path = await chooseProjectToOpen();
    if (path === undefined) path = await askPath('open');
    if (!path) return;
    try {
      setError(null);
      const r = await call<{ state: ProjectState; dataset: DatasetInfo; results: OutputItem[] }>('open_for_review', { path });
      setOffer(null);
      setProject(r.state);
      setDataset(r.dataset);
      setOutput(r.results);
      setScreen('record');
      say(`Opened a review copy of ${r.state.review}. Saving asks for a new name, so the submitted file stays as it was.`);
    } catch (e) {
      setError((e as Error).message);
    }
  };

  /** Opens a project: the one given (a double-clicked .pstat file, or one chosen under Open data), or one the user chooses. */
  const openProject = async (given?: string) => {
    let path: string | null | undefined = given;
    if (!path) {
      if (!(await okToReplace())) return;
      path = await chooseProjectToOpen();
      if (path === undefined) path = await askPath('open');
      if (!path) return;
    }
    try {
      setError(null);
      const r = await call<{ state: ProjectState; dataset: DatasetInfo; results: OutputItem[]; profile?: ProfileOffer; migration?: Migration }>('open_project', { path });
      setMigration(r.migration ?? null);
      setOffer(r.profile && !r.results.length ? r.profile : null);
      setEntering(false);
      setProject(r.state);
      setDataset(r.dataset);
      setOutput(r.results);
      setScreen(r.results.length ? 'output' : 'data');
      const stale = r.results.filter((x) => x.stale).length;
      say(`Opened ${r.state.name}${stale ? `. ${stale} result(s) are out of date.` : '.'}`);
    } catch (e) {
      setError((e as Error).message);
    }
  };

  const loadData = async (file: File, sheet?: string) => {
    setError(null);
    try {
      const base64 = await fileToBase64(file);
      if (!sheet && isTextFile(file.name)) {
        setImporting({ kind: 'file', fileName: file.name, base64 });
        return;
      }
      const r = await call<OpenDataReply>('open_bytes', { file_name: file.name, base64, sheet });
      if ('choose_sheet' in r) {
        setSheetChoice({ fileName: file.name, sheets: r.choose_sheet, pick: (s) => loadData(file, s) });
        return;
      }
      opened(r, file.name);
    } catch (e) {
      setError((e as Error).message);
    }
  };

  /** Opens a data file the window chose by its path. A CSV file with Prism Codebook's dictionary beside it opens as the
   * dictionary describes it; any other text file shows the import preview first. */
  const loadPath = async (path: string, sheet?: string) => {
    setError(null);
    const name = fileName(path);
    try {
      if (!sheet && isTextFile(name)) {
        const { dictionary } = await call<{ dictionary: string | null }>('dictionary_beside', { path });
        if (!dictionary) {
          setImporting({ kind: 'path', fileName: name, path });
          return;
        }
      }
      const r = await call<OpenDataReply>('open_file', { path, sheet });
      if ('choose_sheet' in r) {
        setSheetChoice({ fileName: name, sheets: r.choose_sheet, pick: (s) => loadPath(path, s) });
        return;
      }
      opened(r, name);
    } catch (e) {
      setError((e as Error).message);
    }
  };

  /** Opens an online spreadsheet shared as "anyone with the link". Throws so the dialog can show the reason. */
  const loadSharedSheet = async (url: string, sheet?: string) => {
    setError(null);
    const r = await call<OpenDataReply>('open_shared_sheet', { url, sheet });
    setSheetLinkOpen(false);
    if ('choose_sheet' in r) {
      setSheetChoice({ fileName: 'the online spreadsheet', sheets: r.choose_sheet, pick: (s) => loadSharedSheet(url, s).catch((e: Error) => setError(e.message)) });
      return;
    }
    opened(r, r.dataset.name);
  };

  /** The import preview's Open: the file or the pasted text, read with the settings chosen. */
  const openPreviewed = async (text: string | null, options: TextOptions) => {
    if (!importing) return;
    const r =
      importing.kind === 'file'
        ? await call<Exclude<OpenDataReply, { choose_sheet: string[] }>>('open_bytes', { file_name: importing.fileName, base64: importing.base64, options })
        : importing.kind === 'path'
          ? await call<Exclude<OpenDataReply, { choose_sheet: string[] }>>('open_file', { path: importing.path, options })
          : await call<Exclude<OpenDataReply, { choose_sheet: string[] }>>('paste_dataset', { text, options });
    setImporting(null);
    opened(r, importing.kind === 'paste' ? 'the pasted data' : importing.fileName);
  };

  /** File › New Dataset: no variables and no cases, ready for typing (FAM-01, DAT-04). */
  const newDataset = async () => {
    if (!(await okToReplace())) return;
    try {
      setError(null);
      const r = await call<{ dataset: DatasetInfo; state: ProjectState }>('new_dataset');
      setOffer(null);
      setDataset(r.dataset);
      setProject(r.state);
      setOutput([]);
      setEntering(true);
      setScreen('data');
      setDataTab('data');
      say('New dataset. Add a variable, then type each case in a row.');
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const pasteDataset = async () => {
    if (await okToReplace()) setImporting({ kind: 'paste' });
  };

  /** Shows newly opened data and what happened during the import. */
  const opened = (r: Exclude<OpenDataReply, { choose_sheet: string[] }>, name: string) => {
    setOffer(null);
    setEntering(false);
    setDataset(r.dataset);
    setProject(r.state);
    setOutput([]);
    setScreen('data');
    setDataTab('data');
    const rep = r.report;
    const extra = [
      rep.renamed.length ? `${rep.renamed.length} column name(s) were adjusted to be valid variable names.` : '',
      rep.sheet ? `Sheet "${rep.sheet}".` : '',
      ...rep.notes,
    ].filter(Boolean);
    say(`Opened ${name}: ${rep.rows} cases, ${rep.variables} variables. ${extra.join(' ')}`.trim());
  };

  // File › Import › Value labels from a format catalog (.sas7bcat), for the open .sas7bdat data.
  const catalogRef = useRef<HTMLInputElement>(null);
  const onCatalog = async (file: File | undefined) => {
    if (!file) return;
    try {
      const r = await call<{ notes: string[]; dataset: DatasetInfo }>('load_sas_catalog', { file_name: file.name, base64: await fileToBase64(file) });
      setDataset(r.dataset);
      say(r.notes.join(' '));
      refresh();
    } catch (e) {
      setError((e as Error).message);
    }
  };

  const onFile = async (file: File | undefined) => {
    if (fileRef.current) fileRef.current.value = '';
    if (file) await loadData(file);
  };

  const keys = useRef<(e: KeyboardEvent) => void>(() => {});
  keys.current = (e: KeyboardEvent) => {
    if (e.key === 'F1') {
      e.preventDefault();
      setHelp(helpFor(dialog)?.id ?? null);
      return;
    }
    if (!e.ctrlKey) return;
    const k = e.key.toLowerCase();
    // In a text box, Ctrl+Z and Ctrl+Y undo typing, as everywhere else.
    const el = e.target as HTMLElement | null;
    const typing = !!el && (el.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName));
    if ((k === 'z' || k === 'y') && !typing && !dialog) {
      e.preventDefault();
      undoRedo(k === 'z' && !e.shiftKey);
      return;
    }
    if ((k === 'f' || k === 'g' || k === 'h') && !e.shiftKey && !dialog && dataset) {
      e.preventDefault();
      find(k === 'f' ? 'find' : k === 'h' ? 'replace' : 'goto');
      return;
    }
    if (k === 'k' && !e.shiftKey) {
      e.preventDefault();
      setFindProc((n) => n + 1);
      return;
    }
    if (k === 'h' && e.shiftKey) {
      e.preventDefault();
      setChoosing((c) => !c);
      return;
    }
    if (k === 'n' && !e.shiftKey) {
      e.preventDefault();
      newDataset();
      return;
    }
    if (k === 'o' && !e.shiftKey) {
      e.preventDefault();
      openFile();
    } else if (k === 'o' && e.shiftKey) {
      e.preventDefault();
      openProject();
    } else if (k === 's' && dataset) {
      e.preventDefault();
      saveProject(e.shiftKey);
    }
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => keys.current(e);
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    // In the app window, the browser's reload keys do nothing: a reload there throws away the open work.
    if (!inTauri()) return;
    const noReload = (e: KeyboardEvent) => {
      if (e.key === 'F5' || (e.ctrlKey && e.key.toLowerCase() === 'r')) e.preventDefault();
    };
    // Nor does the browser's own right-click menu, which offers Refresh, except in text boxes and on selected text, where
    // it gives Cut, Copy and Paste.
    const noMenu = (e: MouseEvent) => {
      const el = e.target as HTMLElement | null;
      const editable = !!el && (el.isContentEditable || ['INPUT', 'TEXTAREA'].includes(el.tagName));
      const selected = (window.getSelection()?.toString() ?? '') !== '';
      if (!editable && !selected) e.preventDefault();
    };
    window.addEventListener('keydown', noReload, true);
    window.addEventListener('contextmenu', noMenu);
    return () => {
      window.removeEventListener('keydown', noReload, true);
      window.removeEventListener('contextmenu', noMenu);
    };
  }, []);

  useEffect(() => {
    // In a browser tab, warn before the tab closes with unsaved changes. Not in the app window: its close asks below,
    // and the window has no answer for this browser question, so a reload there would wait on it for ever.
    if (inTauri()) return;
    const onUnload = (e: BeforeUnloadEvent) => {
      if (project?.dirty) e.preventDefault();
    };
    window.addEventListener('beforeunload', onUnload);
    return () => window.removeEventListener('beforeunload', onUnload);
  }, [project?.dirty]);

  // In the app window, closing it with unsaved changes asks the same question as opening another file: save, don't
  // save, or cancel and keep the window open.
  const closeCheck = useRef(okToReplace);
  closeCheck.current = okToReplace;
  useEffect(() => {
    if (!inTauri()) return;
    let unlisten: (() => void) | undefined;
    let gone = false;
    void getCurrentWindow()
      .onCloseRequested(async (event) => {
        if (!(await closeCheck.current())) event.preventDefault();
      })
      .then((f) => (gone ? f() : (unlisten = f)));
    return () => {
      gone = true;
      unlisten?.();
    };
  }, []);

  // A project from another version: what that means here (ARCH-04).
  const [migration, setMigration] = useState<Migration | null>(null);
  // The checks before an export (OUT-05), when they found something.
  const [checking, setChecking] = useState<{ checks: Checks; format: Exclude<ExportFormat, 'r'>; report: boolean } | null>(null);
  /** Exports every result in the output: through a save dialog in the desktop app, as a download in a browser. Results
   * and reports are checked first; anything found is shown before the export goes ahead. */
  const exportOutput = async (format: ExportFormat, report = false, record = false, incomplete: boolean | null = null) => {
    if (format !== 'r' && !record && incomplete === null) {
      try {
        const checks = await call<Checks>('export_check', { report });
        if (checks.critical.length || checks.warnings.some((w) => !w.acknowledged)) {
          setChecking({ checks, format, report });
          return;
        }
      } catch (e) {
        setError((e as Error).message);
        return;
      }
    }
    try {
      const base = `${project?.name ?? dataset?.name ?? 'PrismStatistics'} ${format === 'r' ? 'analysis' : record ? 'record' : format === 'slides' ? 'slides' : 'output'}`;
      const path = await chooseExportPath(format, base);
      if (path === null) return;
      if (path === undefined) {
        const r = await call<{ file_name: string; base64: string; count: number }>('export', { format, report, record, incomplete: !!incomplete });
        download(r.file_name, r.base64, format === 'docx' ? 'application/vnd.openxmlformats-officedocument.wordprocessingml.document' : format === 'pdf' ? 'application/pdf' : format === 'r' ? 'text/plain' : format === 'md' || format === 'tex' ? 'application/zip' : 'text/html');
        say(format === 'r' ? `Wrote the R script ${r.file_name}.` : `Exported ${r.count} result${r.count === 1 ? '' : 's'} to ${r.file_name}.`);
      } else {
        const r = await call<{ path: string; count: number }>('export', { format, path, report, record, incomplete: !!incomplete });
        say(format === 'r' ? `Wrote the R script ${fileName(r.path)}.` : `Exported ${r.count} result${r.count === 1 ? '' : 's'} to ${fileName(r.path)}.`);
      }
    } catch (e) {
      setError((e as Error).message);
    }
  };

  /** File › Export › Data: the dataset itself, as CSV (codes or labels), tab-separated text, .sav, .dta or a workbook. */
  const exportData = async (format: 'csv' | 'csv_labels' | 'tsv' | 'sav' | 'dta' | 'xlsx') => {
    try {
      const ext = format === 'csv_labels' ? 'csv' : format;
      const path = await chooseDataPath(ext, dataset?.name ?? 'data');
      if (path === null) return;
      if (path === undefined) {
        const r = await call<{ file_name: string; base64: string; rows: number; variables: number; notes: string[] }>('export_data', { format });
        download(r.file_name, r.base64, ext === 'csv' ? 'text/csv' : 'application/octet-stream');
        say([`Wrote ${r.rows} cases and ${r.variables} variables to ${r.file_name}.`, ...r.notes].join(' '));
      } else {
        const r = await call<{ path: string; rows: number; variables: number; notes: string[] }>('export_data', { format, path });
        say([`Wrote ${r.rows} cases and ${r.variables} variables to ${fileName(r.path)}.`, ...r.notes].join(' '));
      }
    } catch (e) {
      setError((e as Error).message);
    }
  };

  /** File › Export › Reproduction Package (REP-05): the project, data (or a reference), scripts, record, checksums and
   * a manifest of versions and seeds, in one zip archive. */
  const exportPackage = async (includeData: boolean) => {
    try {
      const path = await chooseDataPath('zip', `${dataset?.name ?? 'data'}-reproduction`);
      if (path === null) return;
      type Made = { file_name?: string; base64?: string; path?: string; files: number; note: string | null };
      const r = await call<Made>('reproduction_package', path === undefined ? { include_data: includeData } : { include_data: includeData, path });
      if (r.base64 && r.file_name) download(r.file_name, r.base64, 'application/zip');
      say([`Wrote the reproduction package (${r.files} files${includeData ? '' : ', without the data'}) to ${fileName(r.path ?? r.file_name ?? '')}.`, r.note ?? ''].join(' ').trim());
    } catch (e) {
      setError((e as Error).message);
    }
  };

  // Work left unsaved by a window that closed or crashed is offered once, at start-up.
  useEffect(() => {
    call<RecoveryCopy[]>('recovery_list')
      .then(setRecovery)
      .catch(() => undefined);
  }, []);

  // Help › Check for Updates' once-a-day check, if the person turned it on: at start-up and then hourly while the window
  // is open, it asks the feed when a day has passed since the last check and only announces a newer version.
  useEffect(() => {
    if (!inTauri()) return;
    const tick = async () => {
      const s = getSettings();
      if (!dailyCheckDue(s.updateDaily, s.updateLastCheck)) return;
      try {
        const st = await call<{ set_up: boolean }>('update.state');
        if (!st.set_up) return;
        const r = await call<{ available: boolean; version?: string }>(s.updateChannel === 'teaching' ? 'update.teaching_check' : 'update.check');
        saveSettings({ ...getSettings(), updateLastCheck: new Date().toISOString() });
        if (r.available) say(`PrismStatistics ${r.version} is available. Help › Check for Updates to install it.`);
      } catch {
        // A daily check that fails says nothing; Help › Check for Updates shows why when the person asks.
      }
    };
    void tick();
    const timer = window.setInterval(tick, 60 * 60 * 1000);
    return () => window.clearInterval(timer);
  }, [say]);

  // A project double-clicked in File Explorer arrives as the program's argument; one opened from the macOS Finder
  // arrives as an event, also while the program is running.
  useEffect(() => {
    if (!inTauri()) return;
    import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke<string | null>('opened_with'))
      .then((path) => {
        if (path) openProject(path);
      })
      .catch(() => undefined);
    let stop: (() => void) | undefined;
    import('@tauri-apps/api/event')
      .then(({ listen }) => listen<string>('open-project', (e) => openProject(e.payload)))
      .then((un) => (stop = un))
      .catch(() => undefined);
    return () => stop?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** Edit › Undo (back) and Redo: the data, the record and the output go back one step. */
  const undoRedo = async (back: boolean) => {
    try {
      const r = await call<{ did: string; dataset: DatasetInfo }>(back ? 'undo' : 'redo');
      setDataset(r.dataset);
      await refresh();
      say(`${back ? 'Undone' : 'Redone'}: ${r.did}.`);
    } catch (e) {
      setError((e as Error).message);
    }
  };
  const find = (mode: 'find' | 'goto' | 'replace') => {
    if (!dataset) return;
    setScreen('data');
    setDataTab('data');
    setFindReq((f) => ({ mode, n: (f?.n ?? 0) + 1 }));
  };

  const needData = !dataset;
  const later = (label: string) => ({ label, later: true });
  // An assignment that limits the procedures dims the others (the engine refuses them too).
  const notAllowed = (id: string) => !!project?.allowed && !project.allowed.includes(commandOf(id));
  const open = (id: string, label: string) => ({ id, label, onSelect: () => openAnalysis(id), disabled: needData || notAllowed(id) });
  // The other Prism apps, each a program of its own. In a browser, which can start none, there is no such menu.
  const otherAppsMenu: MenuEntry[] = prismApps.length ? ['-', { label: 'Other Prism Apps', submenu: prismApps.map((a) => ({ id: `prism_${a.id}`, label: PRISM_APPS[a.id].menu, onSelect: () => openApp(a.id).then((s) => say(s, 9000), (e: Error) => say(e.message, 9000)) })) }] : [];

  const menus: Menu[] = [
    {
      label: 'File',
      items: [
        { id: 'new_dataset', label: 'New Dataset', shortcut: 'Ctrl+N', onSelect: newDataset },
        { id: 'paste_data', label: 'New Dataset from Clipboard…', onSelect: pasteDataset },
        '-',
        { label: 'Open data…', shortcut: 'Ctrl+O', onSelect: openFile },
        { label: 'Open project…', shortcut: 'Ctrl+Shift+O', onSelect: () => openProject() },
        { label: 'Open Example Data…', onSelect: () => setDialog('examples') },
        { label: 'Open for Review…', onSelect: openForReview },
        '-',
        { label: 'Save project', shortcut: 'Ctrl+S', onSelect: () => saveProject(false), disabled: needData },
        { label: 'Save project as…', shortcut: 'Ctrl+Shift+S', onSelect: () => saveProject(true), disabled: needData },
        '-',
        { label: 'Import', submenu: [{ label: 'CSV or TSV file…', onSelect: openFile }, { label: 'Spreadsheet (.xlsx)…', onSelect: openFile }, { label: '.sav, .dta or .sas7bdat file…', onSelect: openFile }, { label: '.jasp file (data only)…', onSelect: openFile }, { label: 'Clipboard (paste as a new dataset)…', onSelect: pasteDataset }, { label: 'Online spreadsheet (shared link)…', onSelect: async () => (await okToReplace()) && setSheetLinkOpen(true) }, { label: 'Value labels from a format catalog (.sas7bcat)…', onSelect: () => catalogRef.current?.click(), disabled: needData }] },
        { label: 'Export', submenu: [{ id: 'disclosure', label: 'Contents and Disclosure…', onSelect: () => setDialog('disclosure'), disabled: needData }, '-', { label: 'Document (.docx)…', onSelect: () => exportOutput('docx'), disabled: !output.length }, { label: 'HTML…', onSelect: () => exportOutput('html'), disabled: !output.length }, { label: 'PDF (tagged, accessible)…', onSelect: () => exportOutput('pdf'), disabled: !output.length }, { label: 'Markdown (with figures, zipped)…', onSelect: () => exportOutput('md'), disabled: !output.length }, { label: 'LaTeX (with figures, zipped)…', onSelect: () => exportOutput('tex'), disabled: !output.length }, { label: 'Presentation (slides)…', onSelect: () => exportOutput('slides'), disabled: !output.length }, { label: 'R script…', onSelect: () => exportOutput('r'), disabled: needData }, '-', { label: 'Data as CSV…', onSelect: () => exportData('csv'), disabled: needData }, { label: 'Data as CSV with value labels…', onSelect: () => exportData('csv_labels'), disabled: needData }, { label: 'Data as tab-separated text…', onSelect: () => exportData('tsv'), disabled: needData }, { label: 'Data as .sav…', onSelect: () => exportData('sav'), disabled: needData }, { label: 'Data as .dta…', onSelect: () => exportData('dta'), disabled: needData }, { label: 'Data as a workbook (.xlsx)…', onSelect: () => exportData('xlsx'), disabled: needData }, '-', { label: 'Reproduction package…', onSelect: () => exportPackage(true), disabled: needData }, { label: 'Reproduction package without the data…', onSelect: () => exportPackage(false), disabled: needData }] },
        { id: 'convert', label: 'Convert Files…', onSelect: () => setDialog('convert') },
      ],
    },
    {
      label: 'Edit',
      items: [
        { label: project?.undo ? `Undo ${project.undo}` : 'Undo', noSearch: true, shortcut: 'Ctrl+Z', onSelect: () => undoRedo(true), disabled: !project?.undo },
        { label: project?.redo ? `Redo ${project.redo}` : 'Redo', noSearch: true, shortcut: 'Ctrl+Y', onSelect: () => undoRedo(false), disabled: !project?.redo },
        '-',
        { label: 'Find…', shortcut: 'Ctrl+F', onSelect: () => find('find'), disabled: needData },
        { label: 'Replace…', shortcut: 'Ctrl+H', onSelect: () => find('replace'), disabled: needData },
        { label: 'Go to Case or Variable…', shortcut: 'Ctrl+G', onSelect: () => find('goto'), disabled: needData },
      ],
    },
    { label: 'View', items: [{ label: 'Data View', onSelect: () => (setScreen('data'), setDataTab('data')), disabled: needData }, { label: 'Variable View', onSelect: () => (setScreen('data'), setDataTab('variables')), disabled: needData }, { label: 'Output', onSelect: () => setScreen('output') }] },
    { label: 'Data', items: [open('sort', 'Sort Cases…'), '-', open('cases_filter', 'Select Cases…'), open('cases_split', 'Split File…'), open('cases_weight', 'Weight Cases…'), { label: 'Merge Files', submenu: [open('add_cases', 'Add Cases…'), open('add_variables', 'Add Variables…')] }, open('aggregate', 'Aggregate…'), open('restructure', 'Restructure…'), open('health', 'Data Health…')] },
    { label: 'Transform', items: [open('compute', 'Compute Variable…'), open('recode', 'Recode…'), open('reverse', 'Reverse Score…'), open('scale', 'Scale Score…'), '-', open('rank', 'Rank Cases…'), open('standardize', 'Standardize (z-scores)…'), open('dates', 'Date and Time…')] },
    {
      label: 'Analyze',
      items: [
        { label: 'Find a Procedure…', shortcut: 'Ctrl+K', noSearch: true, onSelect: () => setFindProc((n) => n + 1) },
        { label: 'Help me choose…', shortcut: 'Ctrl+Shift+H', onSelect: () => setChoosing(true) },
        '-',
        { label: 'Descriptive Statistics', submenu: [{ id: 'frequencies', label: 'Frequencies…', onSelect: () => setDialog('frequencies'), disabled: needData || notAllowed('frequencies') }, { id: 'descriptives', label: 'Descriptives…', onSelect: () => setDialog('descriptives'), disabled: needData || notAllowed('descriptives') }, open('explore', 'Explore…'), open('bootstrap', 'Bootstrap…'), open('crosstabs', 'Crosstabs…'), open('custom_tables', 'Custom Tables…')] },
        {
          label: 'Compare Means',
          submenu: [open('ttest_one_sample', 'One-Sample T Test…'), { id: 'ttest', label: 'Independent-Samples T Test…', onSelect: () => setDialog('ttest'), disabled: needData || notAllowed('ttest') }, open('ttest_paired', 'Paired-Samples T Test…'), open('anova_oneway', 'One-Way ANOVA…'), open('yuen', 'Yuen’s Test (Trimmed Means)…'), open('yuen_paired', 'Paired Yuen Test (Trimmed Means)…'), open('trimmed_anova', 'Robust ANOVA (Trimmed Means)…'), open('anova_factorial', 'Factorial ANOVA…'), open('rm_anova', 'Repeated-Measures ANOVA…'), open('manova', 'MANOVA…')],
        },
        { label: 'Correlate', submenu: [open('correlation', 'Bivariate…'), open('partial_correlation', 'Partial…'), open('canonical', 'Canonical…')] },
        { label: 'Regression', submenu: [open('regression', 'Linear…'), open('robust_regression', 'Robust (Huber M)…'), open('curve', 'Curve Estimation…'), open('mediation', 'Mediation…'), open('moderation', 'Moderation…'), open('logistic', 'Binary Logistic…'), open('firth_logistic', 'Firth Logistic (penalized)…'), open('ordinal_regression', 'Ordinal Logistic…'), open('multinomial_regression', 'Multinomial Logistic…'), open('count_regression', 'Poisson and Negative Binomial…'), open('glm', 'Generalized Linear Model…'), open('panel', 'Panel Data…'), open('pgmm', 'Dynamic Panel (GMM)…'), open('penalized', 'Penalized (Lasso, Ridge, Elastic Net)…')] },
        { label: 'Structural Equation Modeling', submenu: [open('cfa', 'Factor Analysis of a Scale (CFA)…'), open('sem', 'Structural Equation Model…'), open('sem_invariance', 'Measurement Invariance…'), open('pls', 'PLS-SEM…')] },
        { label: 'Complex Samples', submenu: [open('survey_estimates', 'Survey Estimates…'), open('survey_regression', 'Survey Regression…')] },
        { label: 'Time Series', submenu: [open('ts_acf', 'Autocorrelation…'), open('ts_smooth', 'Smoothing…'), open('arima', 'ARIMA…')] },
        { label: 'Survival', submenu: [open('kaplan_meier', 'Kaplan-Meier…'), open('cox_regression', 'Cox Regression…'), open('competing_risks', 'Competing Risks…')] },
        { label: 'Classify', submenu: [open('roc', 'ROC Curve…'), open('lca', 'Latent Class Analysis…'), open('lpa', 'Latent Profile Analysis…'), open('discriminant', 'Discriminant Analysis…'), open('tree', 'Decision Tree…'), open('forest', 'Random Forest…'), open('boost', 'Gradient Boosting…')] },
        { label: 'Quality Control', submenu: [open('spc', 'Control Charts…')] },
        { label: 'Design of Experiments', submenu: [{ id: 'design', label: 'Create Design…', onSelect: () => setDialog('design') }, open('doe_effects', 'Factorial Effects…'), open('rsm', 'Response Surface…'), open('doe_mixture', 'Mixture Model…')] },
        open('meta', 'Meta-Analysis…'),
        { label: 'Causal Effects', submenu: [open('propensity', 'Propensity Scores (weighting, matching)…'), open('iv_regression', 'Instrumental Variables (2SLS)…')] },
        { label: 'Permutation Tests', submenu: [open('perm_two_groups', 'Two Groups…'), open('perm_paired', 'Paired Measures…'), open('perm_correlation', 'Correlation…'), open('perm_anova', 'One-Way ANOVA…')] },
        { label: 'Missing Values', submenu: [open('missing_patterns', 'Missing Data Patterns…'), open('mi_regression', 'Regression with Multiple Imputation…'), open('mi_analysis', 'Analysis with Multiple Imputation…'), { id: 'impute', label: 'Impute Missing Values (keep the datasets)…', onSelect: () => setDialog('impute'), disabled: needData }] },
        { label: 'Mixed Models', submenu: [open('mixed_model', 'Linear Mixed Model…'), open('glmm', 'Generalized Linear Mixed Model…'), open('gee', 'Generalized Estimating Equations…')] },
        { label: 'Dimension Reduction', submenu: [open('factor', 'Factor Analysis…')] },
        { label: 'Mixed Methods', submenu: [open('joint_display', 'Joint Display…')] },
        { label: 'Scale', submenu: [open('reliability', 'Reliability Analysis…'), open('item_analysis', 'Test Scoring and Item Analysis…'), open('kappa', 'Cohen’s Kappa…'), open('fleiss', 'Fleiss’ Kappa…'), open('kripp', 'Krippendorff’s Alpha…'), open('icc', 'Intraclass Correlation…'), open('irt', 'Item Response Theory…')] },
        open('kirkpatrick', 'Training Evaluation (Kirkpatrick Levels)…'),
        {
          label: 'Nonparametric Tests',
          submenu: [open('mann_whitney', 'Mann-Whitney U (2 independent samples)…'), open('wilcoxon', 'Wilcoxon Signed-Rank (2 related samples)…'), open('kruskal', 'Kruskal-Wallis (k independent samples)…'), open('friedman', 'Friedman (k related samples)…'), open('mcnemar', 'McNemar (2 related yes/no measures)…'), open('cochran', 'Cochran’s Q (k related yes/no measures)…'), open('sign_test', 'Sign Test (2 related samples)…'), open('median_test', 'Median Test (k independent samples)…'), open('ks2', 'Kolmogorov-Smirnov (2 independent samples)…'), open('chisq_gof', 'Chi-Square (goodness of fit)…'), open('binomial', 'Binomial…'), open('runs', 'Runs…')],
        },
        '-',
        { id: 'power', label: 'Power Analysis…', onSelect: () => setDialog('power'), disabled: notAllowed('power') },
      ],
    },
    { label: 'Graphs', items: [open('chart_builder', 'Chart Builder…'), open('chart_histogram', 'Histogram…'), open('chart_boxplot', 'Box Plot…'), open('chart_bar', 'Bar Chart…'), open('chart_scatter', 'Scatterplot…'), open('chart_qq', 'Normal Q-Q Plot…')] },
    { label: 'Results', items: [{ label: 'Clear output', disabled: needData, onSelect: async () => (setOutput(await call<OutputItem[]>('clear_results')), refresh()) }] },
    { label: 'Tools', items: [{ label: 'Teaching', submenu: [{ id: 'simulation', label: 'Simulations…', onSelect: () => setDialog('simulation'), disabled: notAllowed('simulation') }, { id: 'practice', label: 'Practice Data…', onSelect: () => setDialog('practice') }, { id: 'assignment', label: project?.assignment ? `Assignment: ${project.assignment}…` : 'Assignment…', onSelect: () => setDialog('assignment'), disabled: needData }] }, '-', { id: 'rcode', label: 'Run R Code…', onSelect: () => setDialog('rcode'), disabled: needData }, { id: 'extensions', label: 'Extensions…', onSelect: () => setDialog('extensions') }, '-', { label: 'AI writing (experimental)…', onSelect: () => setDialog('ai') }, { label: 'Connect an AI assistant…', onSelect: () => setDialog('mcp') }, ...otherAppsMenu, '-', { label: 'Settings…', onSelect: () => setDialog('settings') }] },
    {
      label: 'Help',
      items: [
        { label: 'PrismStatistics Help', shortcut: 'F1', onSelect: () => setHelp(null) },
        { label: 'Help me choose…', onSelect: () => setChoosing(true) },
        { label: 'Getting Started', onSelect: () => setHelp('getting-started') },
        { label: 'Worked Examples', onSelect: () => setHelp('two-groups') },
        { label: 'Glossary', onSelect: () => setHelp('glossary') },
        { label: 'Saving, Backups and Recovery', onSelect: () => setHelp('saving') },
        { label: 'Check for Updates…', onSelect: () => setDialog('updates') },
        { id: 'advisories', label: 'Numerical Advisories…', onSelect: () => setDialog('advisories') },
        { label: 'Create Support Bundle…', onSelect: () => setDialog('support') },
        { label: 'About PrismStatistics', onSelect: () => setDialog('about') },
      ],
    },
  ];

  const rail: { id: Screen; label: string; icon: string }[] = [
    { id: 'home', label: 'Home', icon: 'home' },
    { id: 'data', label: 'Data', icon: 'data' },
    { id: 'output', label: 'Output', icon: 'output' },
    { id: 'report', label: 'Report', icon: 'report' },
    { id: 'script', label: 'Script', icon: 'syntax' },
    { id: 'record', label: 'Record', icon: 'history' },
  ];

  return (
    <HelpContext.Provider value={{ dialog, show: (id) => setHelp(id) }}>
    <div className="app">
      <header className="titlebar">
        <span className="brand">
          <img src={logo} alt="" />
          <span>PrismStatistics</span>
        </span>
        <span className="sep" aria-hidden="true" />
        <span className="proj" title={project?.path ? fileName(project.path) : undefined}>
          {project?.name ?? (dataset ? dataset.name : 'No data open')}
        </span>
        <span className="sep" aria-hidden="true" />
        <span className="proj">{rail.find((r) => r.id === screen)?.label}</span>
        {project && <span className={`saved ${project.dirty ? 'unsaved' : ''}`}>{project.dirty ? (project.path ? 'Unsaved changes' : 'Not saved yet') : 'Saved'}</span>}
        {project?.read_only && (
          <span className="saved unsaved" title={`Saved by ${savedBy(project.read_only)} in a newer project format: open read-only`}>
            Read-only
          </span>
        )}
      </header>
      <MenuBar menus={menus} />
      <div className="toolbar" role="toolbar" aria-label="Quick actions">
        <button type="button" className="tb primary" onClick={openFile}>
          <Icon name="opendata" />
          <span>Open data</span>
        </button>
        <button type="button" className="tb" disabled={needData} onClick={() => saveProject(false)} title="Save project (Ctrl+S)">
          <Icon name="save" />
          <span>Save</span>
        </button>
        <span className="tbsep" />
        <button type="button" className="tb" disabled={needData} onClick={() => setDialog('frequencies')}>
          <Icon name="chart" />
          <span>Frequencies</span>
        </button>
        <button type="button" className="tb" disabled={needData} onClick={() => setDialog('descriptives')}>
          <Icon name="vars" />
          <span>Descriptives</span>
        </button>
        <button type="button" className="tb" disabled={needData} onClick={() => setDialog('ttest')}>
          <Icon name="compare" />
          <span>T test</span>
        </button>
        <span className="tbsep" />
        <button type="button" className="tb" aria-pressed={choosing} onClick={() => setChoosing((c) => !c)} title="Help me choose (Ctrl+Shift+H)">
          <Icon name="bulb" />
          <span>Help me choose</span>
        </button>
        <ProcedureSearch menus={menus} focusSignal={findProc} />
      </div>
      <div className="body">
        <nav className="rail" aria-label="Workspace">
          {rail.map((r) => (
            <button type="button" key={r.id} aria-current={screen === r.id ? 'page' : undefined} onClick={() => setScreen(r.id)}>
              <Icon name={r.icon} />
              <span className="lbl">{r.label}</span>
            </button>
          ))}
        </nav>
        <main className="main">
          {screen === 'data' && dataset && (
            <div className="doctabs" role="tablist" aria-label="Data">
              <button type="button" role="tab" aria-selected={dataTab === 'data'} onClick={() => setDataTab('data')}>
                Data View
              </button>
              <button type="button" role="tab" aria-selected={dataTab === 'variables'} onClick={() => setDataTab('variables')}>
                Variable View
              </button>
            </div>
          )}
          <div className="view" tabIndex={-1}>
            {error && (
              <div className="errbox" role="alert" style={{ marginBottom: 12 }}>
                {error}
              </div>
            )}
            {screen === 'home' && (
              <div className="welcome">
                <div className="hero">
                  <img src={logo} alt="" />
                  <div>
                    <h1>PrismStatistics</h1>
                    <p>Familiar statistics, explained. Part of the PrismOpenResearch suite.</p>
                  </div>
                </div>
                <div className="tiles">
                  <button type="button" className="tile primary" onClick={openFile}>
                    <Icon name="opendata" />
                    Open data
                    <small>CSV, .xlsx, .sav, .dta, .sas7bdat, .jasp</small>
                  </button>
                  <button type="button" className="tile" onClick={newDataset}>
                    <Icon name="vars" />
                    New dataset
                    <small>Type data in, or paste cells</small>
                  </button>
                  <button type="button" className="tile" onClick={() => openProject()}>
                    <Icon name="folder" />
                    Open project
                    <small>.{PROJECT_EXT} file</small>
                  </button>
                  <button type="button" className="tile" disabled={needData} onClick={() => setDialog('ttest')}>
                    <Icon name="compare" />
                    Compare two groups
                    <small>Independent-samples t test</small>
                  </button>
                  <button type="button" className="tile" onClick={() => setDialog('examples')}>
                    <Icon name="data" />
                    Example data
                    <small>Practice datasets and worked examples</small>
                  </button>
                  <button type="button" className="tile" onClick={() => setChoosing(true)}>
                    <Icon name="bulb" />
                    Help me choose
                    <small>Not sure which analysis? Answer a few questions</small>
                  </button>
                  <button type="button" className="tile" onClick={() => setScreen('output')}>
                    <Icon name="output" />
                    Output
                    <small>{output.length} results</small>
                  </button>
                </div>
                <label className="switch welcome-start">
                  <input
                    type="checkbox"
                    checked={showWelcome}
                    onChange={(e) => {
                      setShowWelcome(e.target.checked);
                      saveSettings({ ...getSettings(), showWelcome: e.target.checked });
                      say(e.target.checked ? 'PrismStatistics will open on this screen.' : 'PrismStatistics will open on Data View. Home, on the left, brings this screen back; Tools › Settings turns it on again.');
                    }}
                  />
                  Show this screen when PrismStatistics starts
                </label>
              </div>
            )}
            {screen === 'data' && dataset && offer && (
              <section className="offer" aria-label="Suggested analyses">
                <p>{offer.about}</p>
                <div className="offer-actions">
                  {offer.suggestions.map((s) => (
                    <button
                      key={s.label}
                      type="button"
                      className="btn"
                      onClick={() => {
                        setInitialArgs(s.args);
                        setDialog(s.dialog);
                      }}
                    >
                      {s.label}…
                    </button>
                  ))}
                  <button type="button" className="btn" onClick={() => setOffer(null)} aria-label="Dismiss the suggestions">
                    Dismiss
                  </button>
                </div>
              </section>
            )}
            {screen === 'data' &&
              (dataset ? (
                dataTab === 'data' ? <DataView key={entering ? 'entering' : 'browsing'} dataset={dataset} onEdited={refresh} onGrew={dataChanged} onCopied={say} request={findReq} entering={entering} /> : <VariableView dataset={dataset} onChange={(d) => (setDataset(d), refresh())} />
              ) : (
                <div className="empty-state">
                  <Icon name="data" />
                  <h2>No data open</h2>
                  <div className="offer-actions">
                    <button type="button" className="btn primary" onClick={openFile}>
                      Open data…
                    </button>
                    <button type="button" className="btn" onClick={newDataset}>
                      New dataset
                    </button>
                    <button type="button" className="btn" onClick={() => openProject()}>
                      Open project…
                    </button>
                    <button type="button" className="btn" onClick={() => setDialog('examples')}>
                      Example data…
                    </button>
                  </div>
                </div>
              ))}
            {screen === 'report' && <ReportView results={output} onExport={(f) => exportOutput(f, true)} />}
            {screen === 'script' && <ScriptView text={script} setText={setScript} onRan={(r) => (setOutput(r), refresh())} say={say} />}
            {screen === 'output' && <OutputView items={output} onCopied={say} onChanged={refresh} onDataChanged={async () => (setDataset(await call<DatasetInfo>('dataset')), await refresh())} onExport={exportOutput} onEdit={reopen} aiReady={!!ai?.enabled && !!ai?.installed} hidden={hiddenParagraphs(record, output)} onRecord={() => setScreen('record')} />}
            {screen === 'record' && (project?.has_data ? <RecordView results={output} review={project?.review ?? null} record={record} onChanged={refresh} onExport={(f) => exportOutput(f, false, true)} /> : <p className="muted" style={{ padding: 24 }}>Open data or a project to keep a record of your work.</p>)}
          </div>
        </main>
        {choosing && (
          <ChooserPanel
            dataset={dataset}
            onClose={() => setChoosing(false)}
            onHelp={(id) => setHelp(id)}
            onOpen={(id, args, trail) => {
              // What was asked and answered, with the rules' version, goes into the process record (GUIDE-01).
              if (dataset) call('record_add', { kind: 'guidance', by: 'program', answers: trail.answers, rules: trail.rules, ending: trail.ending }).then(refresh, () => undefined);
              setInitialArgs(args);
              setDialog(id);
              if (Object.keys(args).length && id !== 'power') say('Variables filled in from Help me choose. Check them, then run.');
            }}
          />
        )}
      </div>
      <footer className="ctxbar" aria-label="Analysis context">
        {dataset ? (
          <>
            <span>
              Data <b>{project?.name ?? dataset.name}</b>
            </span>
            <span className="chip">{kept !== null ? `${kept.toLocaleString()} of ${dataset.rows.toLocaleString()} cases selected` : `${dataset.rows.toLocaleString()} cases`}</span>
            {settingChips(cases).map((text, i) => (
              <button key={i} type="button" className={`chip${text.startsWith('No ') ? '' : ' on'}`} onClick={() => setDialog(["cases_filter", "cases_weight", "cases_split"][i])} aria-label={`${text}: change which cases the analyses use`}>
                {text}
              </button>
            ))}
          </>
        ) : (
          <span>Open a data file to begin</span>
        )}
      </footer>
      <input ref={catalogRef} type="file" accept=".sas7bcat" hidden onChange={(e) => (onCatalog(e.target.files?.[0]), (e.target.value = ''))} aria-label="Choose a format catalog (.sas7bcat)" />
      <input ref={fileRef} type="file" accept=".csv,.tsv,.txt,.xlsx,.xlsm,.sav,.zsav,.dta,.sas7bdat,.jasp,.json,text/csv" hidden onChange={(e) => onFile(e.target.files?.[0])} aria-label="Choose a data file" />
      {dialog?.startsWith('cases_') && dataset && (
        <DataSettingsDialog
          dataset={dataset}
          initial={cases}
          focus={dialog.slice(6) as 'filter' | 'split' | 'weight'}
          onPaste={paste}
          onClose={() => setDialog(null)}
          onDone={(s) => (setCases(s), refresh(), say('Analyses run from now on use these cases. Earlier results keep theirs.'))}
        />
      )}
      <JobProgress />
      {recovery.length > 0 && (
        <RecoveryDialog
          copies={recovery}
          onClose={() => setRecovery([])}
          onRecovered={(r) => {
            setRecovery([]);
            setProject(r.state);
            setDataset(r.dataset);
            setOutput(r.results);
            setScreen(r.results.length ? 'output' : 'data');
            say(`Recovered ${r.state.name}. Save it to keep it.`);
          }}
        />
      )}
      {dialog === 'health' && dataset && <DataHealthDialog onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'add_cases' && dataset && <AddCasesDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'add_variables' && dataset && <AddVariablesDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'aggregate' && dataset && <AggregateDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'restructure' && dataset && <RestructureDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'compute' && dataset && <ComputeDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'recode' && dataset && <RecodeDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'scale' && dataset && <ScaleDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'sort' && dataset && <SortDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'rank' && dataset && <RankDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'standardize' && dataset && <StandardizeDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'reverse' && dataset && <ReverseDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'dates' && dataset && <DateDialog dataset={dataset} onPaste={paste} onClose={() => setDialog(null)} onDone={dataChanged} />}
      {dialog === 'ttest' && dataset && (
        <TTestDialog
          dataset={dataset}
          initial={(initialArgs as Partial<TTestSpec>) ?? undefined}
          onPaste={paste}
          onClose={() => setDialog(null)}
          onDone={finished}
        />
      )}
      {(dialog === 'frequencies' || dialog === 'descriptives') && dataset && (
        <DescribeDialog
          kind={dialog}
          dataset={dataset}
          initial={(initialArgs as { variables?: string[]; statistics?: string[] }) ?? undefined}
          onPaste={paste}
          onClose={() => setDialog(null)}
          onDone={finished}
        />
      )}
      {dialog === 'cfa' && dataset && (
        <CfaDialog
          dataset={dataset}
          onPaste={paste}
          onClose={() => setDialog(null)}
          onOpenBuilder={(args) => {
            setInitialArgs(args);
            setDialog('sem');
          }}
          onDone={finished}
        />
      )}
      {(dialog === 'sem' || dialog === 'pls') && dataset && (
        <SemBuilder
          key={`sem:${dialog}`}
          kind={dialog}
          def={ANALYSES[dialog]}
          dataset={dataset}
          initial={initialArgs ? restore(ANALYSES[dialog], initialArgs) : undefined}
          initialArgs={initialArgs}
          onPaste={paste}
          onClose={() => setDialog(null)}
          onDone={finished}
        />
      )}
      {dialog && ANALYSES[dialog] && dialog !== 'sem' && dialog !== 'pls' && dataset && (
        <AnalysisDialog
          key={`analysis:${dialog}`}
          def={ANALYSES[dialog]}
          dataset={dataset}
          initial={initialArgs ? restore(ANALYSES[dialog], initialArgs) : undefined}
          onPaste={paste}
          onClose={() => setDialog(null)}
          onDone={finished}
        />
      )}
      {sheetChoice && (
        <SheetDialog
          fileName={sheetChoice.fileName}
          sheets={sheetChoice.sheets}
          onClose={() => setSheetChoice(null)}
          onPick={(sheet) => {
            const pick = sheetChoice.pick;
            setSheetChoice(null);
            pick(sheet);
          }}
        />
      )}
      {dialog === 'ai' && <AiSettingsDialog onClose={() => setDialog(null)} onChange={setAi} />}
      {dialog === 'mcp' && <AssistantDialog onClose={() => setDialog(null)} />}
      {dialog === 'convert' && <ConvertDialog onClose={() => setDialog(null)} />}
      {dialog === 'examples' && <ExamplesDialog onClose={() => setDialog(null)} onOpen={openExample} onWorked={() => (setDialog(null), setHelp('two-groups'))} />}
      {dialog === 'settings' && <SettingsDialog onClose={() => setDialog(null)} onAi={() => setDialog('ai')} onAssistant={() => setDialog('mcp')} />}
      {dialog === 'design' && (
        <DesignDialog
          onClose={() => setDialog(null)}
          onCreate={async (spec) => {
            if (!(await okToReplace())) return;
            const r = await call<{ report: ImportReport; dataset: DatasetInfo; state: ProjectState; outputs: OutputItem[] }>('create_design', spec);
            setDialog(null);
            opened(r, r.dataset.name);
            setOutput(r.outputs);
            setScreen('output');
          }}
        />
      )}
      {dialog === 'power' && (
        <PowerDialog
          initial={initialArgs ?? undefined}
          onPaste={paste}
          onClose={() => setDialog(null)}
          onDone={finished}
        />
      )}
      {sheetLinkOpen && <SharedSheetDialog onOpen={loadSharedSheet} onClose={() => setSheetLinkOpen(false)} />}
      {migration && (
        <Modal
          title={migration.read_only ? 'Opened read-only' : 'A project from another version'}
          onClose={() => setMigration(null)}
          footer={
            <button type="button" className="btn primary" onClick={() => setMigration(null)}>
              OK
            </button>
          }
        >
          <p>
            Saved by {savedBy(migration.saved_by)}; this is PrismStatistics {migration.now}.
          </p>
          <ul className="checklist">
            {migration.notes.map((n) => (
              <li key={n}>{n}</li>
            ))}
          </ul>
        </Modal>
      )}
      {checking && <ExportCheckDialog checks={checking.checks} format={checking.format} onClose={() => setChecking(null)} onExport={(incomplete) => (setChecking(null), exportOutput(checking.format, checking.report, false, incomplete))} />}
      {importing && <ImportPreviewDialog source={importing} onOpen={openPreviewed} onClose={() => setImporting(null)} />}
      {dialog === 'updates' && <UpdatesDialog onClose={() => setDialog(null)} />}
      {dialog === 'advisories' && <AdvisoriesDialog onClose={() => setDialog(null)} onChanged={refresh} />}
      {dialog === 'support' && <SupportDialog onClose={() => setDialog(null)} say={say} />}
      {dialog === 'simulation' && (
        <SimulationDialog
          onPaste={paste}
          onClose={() => setDialog(null)}
          onDone={finished}
        />
      )}
      {dialog === 'extensions' && (
        <ExtensionsDialog
          dataset={dataset}
          onClose={() => setDialog(null)}
          onDone={finished}
        />
      )}
      {dialog === 'rcode' && (
        <RCodeDialog
          onClose={() => setDialog(null)}
          onDone={finished}
        />
      )}
      {dialog === 'disclosure' && <DisclosureDialog onClose={() => setDialog(null)} onChanged={refresh} />}
      {dialog === 'assignment' && <AssignmentDialog onClose={() => setDialog(null)} onChanged={refresh} onPractice={() => setDialog('practice_assigned')} />}
      {(dialog === 'practice' || dialog === 'practice_assigned') && (
        <PracticeDialog
          fromAssignment={dialog === 'practice_assigned'}
          onClose={() => setDialog(null)}
          onDone={async (r) => {
            if (!(await okToReplace())) return;
            setDialog(null);
            setOffer(null);
            setEntering(false);
            setDataset(r.dataset);
            setProject(r.state);
            setOutput([]);
            setScreen('data');
            setDataTab('data');
            say(`Made ${r.cases} cases of practice data (seed ${r.seed}).`);
          }}
        />
      )}
      {dialog === 'impute' && dataset && (
        <ImputeDialog
          dataset={dataset}
          onClose={() => setDialog(null)}
          onDone={async (r) => {
            if (!(await okToReplace())) return;
            setDialog(null);
            setOffer(null);
            setEntering(false);
            setDataset(r.dataset);
            setProject(r.state);
            setOutput([]);
            setScreen('data');
            setDataTab('data');
            say(`Imputed ${r.imputations} datasets of ${r.cases} cases (seed ${r.seed}), one under another; imp 0 is the data as they were.`);
          }}
        />
      )}
      {dialog === 'about' && (
        <div className="overlay open" onKeyDown={(e) => e.key === 'Escape' && setDialog(null)}>
          <div className="dialog" role="dialog" aria-modal="true" aria-labelledby="aboutTitle" style={{ width: 'min(460px,100%)' }}>
            <header>
              <h2 id="aboutTitle">About PrismStatistics</h2>
              <button type="button" className="iconbtn x" aria-label="Close" onClick={() => setDialog(null)} autoFocus>
                <Icon name="close" />
              </button>
            </header>
            <div className="dbody">
              <p style={{ margin: 0 }}>Version {__APP_VERSION__}, teaching preview. Part of the PrismOpenResearch suite. Statistics are shared with PrismQDA and checked against R.</p>
              <p className="muted" style={{ margin: 0 }}>Apache License 2.0.</p>
            </div>
          </div>
        </div>
      )}
      <div className={`toast ${toast ? 'show' : ''}`} role="status" aria-live="polite">
        {toast}
      </div>
      {/* The key has its own prefix: a help page's id is often the same as its dialog's, and two siblings with one key
          leave React with a stray copy of the dialog. */}
      {help !== undefined && <HelpDialog key={`help:${help ?? ''}`} start={help} onClose={() => setHelp(undefined)} onExample={openExample} />}
      {/* These two questions are asked while another dialog (Impute, Practice, Create Design…) is still open, so they come
          last: overlays stack in document order, and one drawn earlier would sit behind the dialog that asked. */}
      {pathPrompt && (
        <PathDialog
          title={pathPrompt.mode === 'open' ? 'Open project' : 'Save project'}
          action={pathPrompt.mode === 'open' ? 'Open' : 'Save'}
          initial={project?.path ?? ''}
          onClose={() => (pathPrompt.resolve(null), setPathPrompt(null))}
          onSubmit={(p) => (pathPrompt.resolve(p), setPathPrompt(null))}
        />
      )}
      {unsaved && (
        <UnsavedDialog
          onClose={() => (unsaved.resolve(false), setUnsaved(null))}
          onDiscard={() => (unsaved.resolve(true), setUnsaved(null))}
          onSave={() => ((unsaved.resolve as (v: boolean | 'save') => void)('save'), setUnsaved(null))}
        />
      )}
    </div>
    </HelpContext.Provider>
  );
}
