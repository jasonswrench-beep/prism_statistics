// The other Prism apps the buttons open (components/OtherApp.tsx, Tools › Other Prism Apps). Each is a program of its own: the desktop
// shell finds and starts it, or opens Prism Hub to get it (app/src-tauri/src/prism_apps.rs).

import { call } from './bridge';

export type AppId = 'power' | 'meta' | 'sem' | 'reliability';

export interface OtherPrismApp {
  id: AppId;
  /** Whether it is on this computer. */
  found: boolean;
}

export const PRISM_APPS: Record<AppId, { name: string; menu: string; more: string }> = {
  power: { name: 'Prism Power', menu: 'Prism Power (sample size and power)', more: 'has more tests, effect size tools, plots, and a methods paragraph' },
  meta: { name: 'Prism Meta', menu: 'Prism Meta (meta-analysis)', more: 'is made for whole meta-analyses: a study table, publication bias checks, and a report' },
  sem: { name: 'Prism SEM', menu: 'Prism SEM (structural equation models)', more: 'is made for structural equation models: draw them, compare them, and build a report' },
  reliability: { name: 'Prism Reliability', menu: 'Prism Reliability (agreement between raters)', more: 'gives more agreement coefficients for ratings, and builds a report' },
};

/** The app that goes further with an analysis, by its command, if there is one. */
export function appFor(command: string): AppId | null {
  if (command === 'power') return 'power';
  if (command === 'meta') return 'meta';
  if (command === 'sem' || command === 'sem_invariance') return 'sem';
  if (['kappa', 'fleiss', 'kripp', 'icc'].includes(command)) return 'reliability';
  return null;
}

/** The apps that can be had on this kind of computer. None in a browser, which can start no program. */
export function otherApps(): Promise<OtherPrismApp[]> {
  return call<OtherPrismApp[]>('apps.state').catch(() => []);
}

/** What to say after a button was pressed. */
export function opened(id: AppId, did: 'app' | 'hub' | 'page'): string {
  const { name } = PRISM_APPS[id];
  if (did === 'app') return `Opening ${name}.`;
  if (did === 'hub') return `${name} isn’t on this computer yet. Prism Hub is opening: choose Install beside ${name}.`;
  return `${name} isn’t on this computer yet. The download page of Prism Hub is opening in your browser: install Prism Hub, then choose Install in it beside ${name}.`;
}

/** Starts the app, or opens the place to get it, and gives the sentence that says which. */
export async function openApp(id: AppId): Promise<string> {
  const { did } = await call<{ did: 'app' | 'hub' | 'page' }>('apps.open', { id });
  return opened(id, did);
}
