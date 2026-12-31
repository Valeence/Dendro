// What a button of the mouse can do.
import type { Mapping } from './devices';

export const ACTIONS = {
  buttons: { left: [128, 1, 0, 1], right: [128, 1, 0, 2], middle: [128, 1, 0, 4], back: [128, 1, 0, 8], forward: [128, 1, 0, 16] },
  mouse: {
    dpiUp: [144, 3, 0, 0],
    dpiDown: [144, 4, 0, 0],
    dpiCycle: [144, 5, 0, 0],
    dpiDefault: [144, 6, 0, 0],
    dpiShift: [144, 7, 0, 0],
    profileNext: [144, 8, 0, 0],
    profilePrevious: [144, 9, 0, 0],
    profileCycle: [144, 10, 0, 0],
    gShift: [144, 11, 0, 0],
    battery: [144, 12, 0, 0],
    scrollDown: [144, 16, 0, 0],
    scrollUp: [144, 17, 0, 0],
  },
  media: {
    play: [128, 3, 0, 205],
    next: [128, 3, 0, 181],
    previous: [128, 3, 0, 182],
    volumeDown: [128, 3, 0, 234],
    volumeUp: [128, 3, 0, 233],
    mute: [128, 3, 0, 226],
  },
} satisfies Record<string, Record<string, Mapping>>;
export type ActionGroup = keyof typeof ACTIONS;
export type Action = { [G in ActionGroup]: keyof (typeof ACTIONS)[G] }[ActionGroup] | 'none';

export const NOTHING: Mapping = [255, 255, 255, 255];
export const isShortcut = ([kind, use]: Mapping) => kind === 128 && use === 2;

export const actionOf = (mapping: Mapping): Action | null => {
  const wanted = mapping.join();
  if (wanted === NOTHING.join()) return 'none';
  const found = Object.values(ACTIONS)
    .flatMap((group) => Object.entries(group))
    .find(([, known]) => known.join() === wanted);
  return found ? (found[0] as Action) : null;
};
export const mappingOf = (action: Action): Mapping =>
  (Object.assign({}, ...Object.values(ACTIONS)) as Record<string, Mapping>)[action] ?? NOTHING;

/** The bit of each modifier. */
export const MODIFIERS = { ctrl: 1, shift: 2, alt: 4, win: 8 } as const;
export type Modifier = keyof typeof MODIFIERS;

const NAMED = {
  escape: 41,
  tab: 43,
  enter: 40,
  space: 44,
  backspace: 42,
  delete: 76,
  insert: 73,
  home: 74,
  end: 77,
  pageUp: 75,
  pageDown: 78,
  left: 80,
  up: 82,
  down: 81,
  right: 79,
  pause: 72,
} as const;
export type KeyName = keyof typeof NAMED;

/** Every key a button can press. The place of the letters depends on the keyboard. */
export const keyList = (letters: number[], names: Record<KeyName, string>): Array<{ code: number; label: string }> => [
  ...letters.map((code, index) => ({ code, label: String.fromCharCode(65 + index) })),
  ...Array.from({ length: 10 }, (_, index) => ({ code: 30 + index, label: String((index + 1) % 10) })),
  ...Array.from({ length: 12 }, (_, index) => ({ code: 58 + index, label: `F${index + 1}` })),
  ...(Object.keys(NAMED) as KeyName[]).map((name) => ({ code: NAMED[name] as number, label: names[name] })),
];
