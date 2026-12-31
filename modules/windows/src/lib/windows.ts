// The open windows and the saved rules, as `src-tauri/src/keeper.rs` sends them.
import { listen } from '@tauri-apps/api/event';
import { invoke, isTauri } from '@dendro/lib/native';

export type Align = 'left' | 'center' | 'right';

export interface Rule {
  id: string;
  name: string;
  /** The program, such as `chrome.exe`. Empty for any. */
  exe: string;
  /** What the title contains. Empty for any. */
  title: string;
  width: number;
  height: number;
  align: Align;
  borderless: boolean;
  /** Applied by itself when the window comes to the front. */
  auto: boolean;
  /** Applied by itself only when the window covers the screen. */
  fullOnly: boolean;
}

export interface OpenWindow {
  handle: number;
  pid: number;
  exe: string;
  title: string;
  minimized: boolean;
  /** Dendro has placed it and can put it back. */
  placed: boolean;
  /** The rule made for it, or null when only the default one applies. */
  rule: string | null;
  screenWidth: number;
  screenHeight: number;
}

export interface WindowsState {
  windows: OpenWindow[];
  /** The default rule is always there, and last. */
  rules: Rule[];
  /** Whether Ctrl+Alt+F is ours: another app may already use it. */
  shortcut: boolean;
}

export type Problem =
  | 'gone'
  | 'minimized'
  | 'hung'
  | 'size'
  | 'borders'
  | 'refused'
  | 'stuck'
  | 'gameMode'
  | 'resized'
  | 'noWindow'
  | 'rules';

export type Notice = { type: 'restoredAll' } | { type: 'problem'; problem: Problem; exe: string; title: string };

/** The rule of the windows that have none of their own. */
export const DEFAULT = 'default';
export const SHORTCUT = 'Ctrl+Alt+F';
export const LIMITS = { width: [320, 16384], height: [200, 8640] } as const;

const windowKey = ({ handle, pid }: OpenWindow) => `${handle}:${pid}`;

// --- Preview ---

/** Shown in a browser, where there is no window to place. `?screen=3440x1440` changes the screen. */
const [screenWidth, screenHeight] = (
  new URLSearchParams(typeof location === 'undefined' ? '' : location.search).get('screen') ?? '5120x1440'
)
  .split('x')
  .map(Number);
const open = (handle: number, exe: string, title: string, more: Partial<OpenWindow> = {}): OpenWindow => ({
  handle,
  pid: 1,
  exe,
  title,
  minimized: false,
  placed: false,
  rule: null,
  screenWidth,
  screenHeight,
  ...more,
});
const saved = (id: string, name: string, exe: string, more: Partial<Rule> = {}): Rule => ({
  id,
  name,
  exe,
  title: '',
  width: Math.round((screenHeight * 16) / 9),
  height: screenHeight,
  align: 'center',
  borderless: false,
  auto: false,
  fullOnly: false,
  ...more,
});
let preview: WindowsState = {
  windows: [
    open(1, 'chrome.exe', 'Dendro · GitHub', { rule: 'chrome', placed: true }),
    open(2, 'Code.exe', 'rules.rs · Dendro'),
    open(3, 'Discord.exe', '#général'),
    open(4, 'Spotify.exe', 'Spotify Premium', { minimized: true }),
    open(5, 'explorer.exe', 'Téléchargements'),
  ],
  rules: [
    saved('chrome', 'Google Chrome', 'chrome.exe', { auto: true, fullOnly: true }),
    saved('cs2', 'Counter-Strike 2', 'cs2.exe', {
      width: Math.round((screenHeight * 4) / 3),
      borderless: true,
      auto: true,
      fullOnly: true,
    }),
    saved(DEFAULT, DEFAULT, ''),
  ],
  shortcut: true,
};
const change = (patch: Partial<WindowsState>) => {
  preview = { ...preview, ...patch };
  return Promise.resolve(preview);
};
const matching = (rules: Rule[], window: OpenWindow) =>
  rules.find((rule) => rule.id !== DEFAULT && rule.exe.toLowerCase() === window.exe.toLowerCase())?.id ?? null;
const keepRule = (rule: Rule) => {
  const known = preview.rules.some(({ id }) => id === rule.id);
  const rules = known
    ? preview.rules.map((other) => (other.id === rule.id ? rule : other))
    : [...preview.rules.slice(0, -1), rule, ...preview.rules.slice(-1)];
  return change({ rules, windows: preview.windows.map((window) => ({ ...window, rule: matching(rules, window) })) });
};
const setPlaced = (which: (window: OpenWindow) => boolean, placed: boolean) =>
  change({ windows: preview.windows.map((window) => (which(window) ? { ...window, placed } : window)) });

// --- Commands ---

/** Each one resolves to the new state, or rejects with a `Problem`. */
export const windows = {
  state: () => (isTauri ? invoke<WindowsState>('windows_state') : Promise.resolve(preview)),
  place: async ({ handle, pid }: OpenWindow, rule: Rule) => {
    if (isTauri) return invoke<WindowsState>('windows_place', { handle, pid, rule });
    await keepRule(rule);
    return setPlaced((window) => window.handle === handle, true);
  },
  restore: ({ handle }: OpenWindow) =>
    isTauri
      ? invoke<WindowsState>('windows_restore', { handle })
      : setPlaced((window) => window.handle === handle, false),
  restoreAll: () => (isTauri ? invoke<WindowsState>('windows_restore_all') : setPlaced(() => true, false)),
  save: (rule: Rule) => (isTauri ? invoke<WindowsState>('windows_save', { rule }) : keepRule(rule)),
  forget: ({ id }: Rule) =>
    isTauri
      ? invoke<WindowsState>('windows_forget', { id })
      : change({
          rules: preview.rules.filter((rule) => rule.id !== id),
          windows: preview.windows.map((window) =>
            window.rule === id ? { ...window, rule: null, placed: false } : window,
          ),
        }),
  /** Asks for a program and resolves to its name, or null when the choice is cancelled. */
  browse: () => (isTauri ? invoke<string | null>('windows_browse') : Promise.resolve('blender.exe')),
};

const icons = new Map<string, Promise<string | null>>();
/** The icon of a window as an image address, or null when it has none. */
export const windowIcon = (window: OpenWindow) => {
  const key = windowKey(window);
  let icon = icons.get(key);
  if (!icon) {
    icon = isTauri
      ? invoke<string | null>('windows_icon', { handle: window.handle, pid: window.pid }).catch(() => null)
      : Promise.resolve(null);
    icons.set(key, icon);
  }
  return icon;
};

/** Calls back on every change of the state and on what happens away from the page. */
export const watchWindows = (onState: (state: WindowsState) => void, onNotice: (notice: Notice) => void) => {
  if (!isTauri) return () => undefined;
  const events = [
    listen<WindowsState>('windows-state', ({ payload }) => onState(payload)),
    listen<Notice>('windows-notice', ({ payload }) => onNotice(payload)),
  ];
  return () => events.forEach((event) => void event.then((stop) => stop()).catch(() => undefined));
};

// --- Names ---

/** Hosts the apps of the Microsoft Store, which only their title tells apart. */
const STORE_HOST = 'applicationframehost';
const NAMES: Record<string, string | { fr: string; en: string }> = {
  chrome: 'Google Chrome',
  msedge: 'Microsoft Edge',
  firefox: 'Firefox',
  explorer: { fr: 'Explorateur de fichiers', en: 'File Explorer' },
  code: 'Visual Studio Code',
  cs2: 'Counter-Strike 2',
  vlc: 'VLC',
  notepad: { fr: 'Bloc-notes', en: 'Notepad' },
  taskmgr: { fr: 'Gestionnaire des tâches', en: 'Task Manager' },
  winword: 'Word',
  powerpnt: 'PowerPoint',
  windowsterminal: 'Terminal',
};
const stem = (exe: string) => exe.replace(/\.exe$/i, '');

/** The name people know an app by. */
export const appName = (exe: string, title: string, language: 'fr' | 'en'): string => {
  const program = stem(exe);
  if (!program || program.toLowerCase() === STORE_HOST) return title || program;
  const known = NAMES[program.toLowerCase()];
  if (known) return typeof known === 'string' ? known : known[language];
  return program[0].toUpperCase() + program.slice(1);
};

// --- Rules ---

const sameProgram = (exe: string, program: string) => stem(exe).toLowerCase() === program;
export const isCs2 = (exe: string) => sameProgram(exe, 'cs2');

/** A first rule for an app, which starts from the default one. */
export const newRule = (
  { rules }: WindowsState,
  { exe, title }: { exe: string; title: string },
  language: 'fr' | 'en',
): Rule => {
  const base = rules[rules.length - 1];
  const name = appName(exe, title, language).slice(0, 200);
  let unique = name;
  for (let count = 2; rules.some((rule) => rule.name === unique); count += 1) unique = `${name} ${count}`;
  const rule: Rule = {
    ...base,
    id: crypto.randomUUID(),
    name: unique,
    exe,
    title: sameProgram(exe, STORE_HOST) ? title.slice(0, 150) : '',
    auto: false,
    fullOnly: false,
  };
  // The game draws its 4:3 picture stretched, unless its window has that shape.
  return isCs2(exe)
    ? { ...rule, width: Math.round((base.height * 4) / 3), borderless: true, fullOnly: true }
    : rule;
};

export const sameRule = (a: Rule, b: Rule) => (Object.keys(a) as Array<keyof Rule>).every((key) => a[key] === b[key]);

export const isValid = (rule: Rule) =>
  rule.name.trim() !== '' &&
  rule.width >= LIMITS.width[0] &&
  rule.width <= LIMITS.width[1] &&
  rule.height >= LIMITS.height[0] &&
  rule.height <= LIMITS.height[1] &&
  !/[\\/:"<>|?*]/.test(rule.exe) &&
  (rule.id === DEFAULT || rule.exe.trim() !== '' || rule.title.trim() !== '');

export type SizeName = 'half' | '4:3' | '16:9' | '21:9' | 'full';

/** The usual widths for a screen, each at its full height. */
export const usualSizes = (width: number, height: number): Array<{ id: SizeName; width: number }> => {
  const ratios: Array<{ id: SizeName; width: number }> = [
    { id: '4:3', width: Math.round((height * 4) / 3) },
    { id: '16:9', width: Math.round((height * 16) / 9) },
    { id: '21:9', width: Math.round((height * 43) / 18) },
  ];
  const narrower = ratios.filter((size) => size.width < width - 8);
  const half = Math.round(width / 2);
  const sizes = narrower.some((size) => Math.abs(size.width - half) < 8)
    ? narrower
    : [...narrower, { id: 'half' as const, width: half }];
  return [...sizes.sort((a, b) => a.width - b.width), { id: 'full', width }];
};
