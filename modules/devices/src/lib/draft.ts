import { useEffect, useState } from 'react';
import { same } from './tune';

/**
 * Values being changed, on top of those the device has. They are given up when the device no longer
 * has the values they started from. `hold` stops the regular readings meanwhile.
 */
export const useDraft = <T>(base: T, hold: (on: boolean) => void) => {
  const from = JSON.stringify(base);
  const [draft, setDraft] = useState<{ from: string; value: T } | null>(null);
  const value = draft?.from === from ? draft.value : base;
  const changed = !same(value, base);
  // Otherwise it would come back with the values it started from.
  useEffect(() => setDraft(null), [from]);
  useEffect(() => {
    hold(changed);
    return () => hold(false);
  }, [changed, hold]);
  return { value, changed, set: (next: T) => setDraft({ from, value: next }), reset: () => setDraft(null) };
};
