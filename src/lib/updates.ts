// Which updates are waiting, and how they are all installed.
import { useEffect, useState } from 'react';
import { store, type ModuleEntry, type Store } from './store';

/** Whether another version than the installed one is published. */
export const isOutdated = (entry: ModuleEntry): boolean =>
  entry.installed !== null && entry.latest !== null && entry.installed !== entry.latest;

/** Time for the first step of a module to show in the store after it was asked for. */
const GRACE = 900;

/** Updates the modules, then Dendro, since its own update closes everything. */
export const useUpdateAll = (state: Store | null) => {
  const [pending, setPending] = useState(false);
  const working = state?.modules.some((entry) => entry.step !== null) ?? false;

  useEffect(() => {
    if (!pending || working) return undefined;
    const timer = window.setTimeout(() => {
      setPending(false);
      if (state?.latest) store.update();
    }, GRACE);
    return () => window.clearTimeout(timer);
  }, [pending, working, state?.latest]);

  const start = () => {
    const outdated = state?.modules.filter(isOutdated) ?? [];
    outdated.forEach((entry) => store.install(entry.id));
    if (outdated.length > 0) setPending(true);
    else store.update();
  };
  return { start, running: pending || working || (state?.updating ?? null) !== null };
};
