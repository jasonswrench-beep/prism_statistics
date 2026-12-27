// A line in an analysis's dialog saying that another Prism app goes further, with a button that opens it, or that opens Prism Hub to get it.
// Nothing shows where there is no such app: in a browser, or on a Mac when the app has no Mac version.

import { useEffect, useState } from 'react';
import { openApp, otherApps, PRISM_APPS, type AppId } from '../prismapps';

/** Whether the app is on this computer; null when it can't be had here, or isn't known yet. Looked for again when the person comes back
 *  to this window, perhaps from installing it. */
export function useOtherApp(id: AppId | null): boolean | null {
  const [found, setFound] = useState<boolean | null>(null);
  useEffect(() => {
    setFound(null);
    if (!id) return;
    let live = true;
    const look = () => void otherApps().then((apps) => live && setFound(apps.find((a) => a.id === id)?.found ?? null));
    look();
    window.addEventListener('focus', look);
    return () => {
      live = false;
      window.removeEventListener('focus', look);
    };
  }, [id]);
  return found;
}

export function OtherApp({ id }: { id: AppId }) {
  const found = useOtherApp(id);
  const [said, setSaid] = useState('');
  if (found === null) return null;
  const { name, more } = PRISM_APPS[id];
  const press = async () => {
    setSaid('');
    setSaid(await openApp(id).catch((e: Error) => e.message));
  };
  return (
    <p className="fieldhint otherapp">
      <span>
        {name}, a separate free app, {more}. <span role="status">{said}</span>
      </span>
      <button type="button" className="btn small" onClick={press}>
        {found ? `Open ${name}` : `Get ${name}`}
      </button>
    </p>
  );
}
