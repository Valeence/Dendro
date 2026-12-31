// What a browser shows, where there is neither Windows nor a Mac. `?state=` chooses what happens:
// new, key, offline, connecting, lost, changed, outside, empty, taken, sending, companion, battery.
import type { Entry, Frame, Mac, Metrics, Progress, Remote, Run, State } from './remote';

const query = new URLSearchParams(typeof location === 'undefined' ? '' : location.search);
const scene = query.get('state');
const wait = (time: number) => new Promise<void>((resolve) => setTimeout(resolve, time));
const never = new Promise<never>(() => undefined);

const FINGERPRINT = 'SHA256:q7Xo2ZlTf0mKc9VhNwE4uYRb1sJdPiA6gLxQtF8eMzU';
const mac: Mac = {
  name: 'Mac mini',
  address: '192.168.1.20',
  user: 'marie',
  fingerprint: FINGERPRINT,
  wakes: true,
  outside: scene === 'outside' ? 'maison.example.org:51820' : null,
};
const away = ['offline', 'connecting', 'lost', 'changed'].includes(scene ?? '');
let state: State = {
  mac: scene === 'new' || scene === 'key' ? null : mac,
  connected: scene !== 'new' && scene !== 'key' && !away,
  outside: scene === 'outside',
  lost: scene === 'lost',
};
const change = async (patch: Partial<State>) => {
  await wait(900);
  state = { ...state, lost: false, ...patch };
  return state;
};

const GB = 1024 ** 3;
let load = 14;
const metrics = async (): Promise<Metrics> => {
  await wait(250);
  load = Math.min(82, Math.max(4, load + (Math.random() - 0.48) * 16));
  return {
    os: 'macOS 26.1',
    name: mac.name,
    chip: 'Apple M4',
    cores: 10,
    uptime: 3 * 86400 + 4 * 3600,
    cpu: load,
    ram: 16 * GB,
    used: 9.4 * GB,
    disk: 494e9,
    free: 212e9,
    battery: scene === 'battery' ? { level: 78, charging: true } : null,
  };
};

// --- Files ---

const HOME = '/Users/marie';
const day = (days: number) => 1_790_000_000 - days * 86400;
const folder = (name: string, days: number): Entry => ({
  name, folder: true, other: false, size: null, modified: day(days),
});
const file = (name: string, size: number, days: number): Entry => ({
  name, folder: false, other: false, size, modified: day(days),
});
const disk = new Map<string, Entry[]>([
  [
    HOME,
    [
      folder('Bureau', 0), folder('Documents', 2), folder('Films', 31), folder('Images', 6),
      folder('Musique', 90), folder('Téléchargements', 1), folder('.config', 12),
      file('Budget vacances.numbers', 284_000, 3), file('Lettre.pdf', 96_400, 8),
      file('Montage final.mov', 2_840_000_000, 5), file('notes.txt', 1_240, 1), file('.zshrc', 420, 40),
      file('Sauvegarde du site, version envoyée à l’imprimeur le 12 septembre.zip', 48_200_000, 14),
    ],
  ],
  [`${HOME}/Documents`, [folder('Projets', 4), file('Contrat.pdf', 182_000, 20)]],
]);
const inside = (path: string) => disk.get(path) ?? [];
let stopped = false;
const move = async (total: number, follow: (progress: Progress) => void, files = 1) => {
  stopped = false;
  for (let index = 0; index < files; index += 1) {
    for (let step = 0; step <= 30; step += 1) {
      if (stopped) throw 'cancelled';
      follow({ file: index, done: (total * step) / 30, total });
      // Held in the middle, to look at it.
      if (scene === 'sending' && step === 13) await never;
      await wait(90);
    }
  }
};
const OFFER = [
  { name: 'Photos du week-end.zip', size: 214_000_000, taken: scene === 'taken' },
  { name: 'Lettre.pdf', size: 97_000, taken: scene === 'taken' },
];

// --- Terminal ---

const prompt: Run[] = [
  { text: 'marie@mac-mini', cells: 14, ink: '10' },
  { text: ' ~ % ', cells: 5 },
];
const plain = (text: string): Run[] => (text ? [{ text, cells: text.length }] : []);
const history: Run[][] = [
  plain('Last login: Tue Sep 22 09:41:07 on ttys001'),
  [...prompt, ...plain('ls -p')],
  [
    { text: 'Bureau/', cells: 7, ink: '12', bold: true },
    ...plain('          '),
    { text: 'Films/', cells: 6, ink: '12', bold: true },
    ...plain('           Lettre.pdf       notes.txt'),
  ],
  [
    { text: 'Documents/', cells: 10, ink: '12', bold: true },
    ...plain('       '),
    { text: 'Images/', cells: 7, ink: '12', bold: true },
    ...plain('          Montage final.mov'),
  ],
  [...prompt, ...plain('df -h /')],
  plain('Filesystem      Size   Used  Avail Capacity  Mounted on'),
  plain('/dev/disk3s1s1  460Gi   12Gi  198Gi     6%    /'),
];
let rows = 24;
let typed = '';
let version = 1;
let changed = () => undefined as void;
const frame = (): Frame => {
  const all = [...history, [...prompt, ...plain(typed)]].slice(-rows);
  return {
    version,
    lines: Array.from({ length: rows }, (_, row) => [row, all[row] ?? []]),
    rows,
    cursor: [all.length - 1, 19 + typed.length],
    back: 0,
    app_cursor: false,
    bracketed_paste: true,
    alternate: false,
  };
};
const redraw = () => {
  version += 1;
  changed();
};

export const preview: Remote = {
  state: async () => state,
  invite: async (french) =>
    `/bin/sh -c 'set -e; entry="$1"; folder="$HOME/.ssh"; file="$folder/authorized_keys"; umask 077; mkdir -p "$folder"; touch "$file"; grep -qxF "$entry" "$file" || printf "%s\\n" "$entry" >> "$file"; printf "%s %s\\n" "$2" "$(ipconfig getifaddr en0)" "$3" "$(id -un)"' 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExemple dendro-remote' '${french ? "Adresse' 'Utilisateur" : "Address' 'User"}'`,
  look: async () => {
    await wait(700);
    if (scene === 'offline') throw 'unreachable';
    return FINGERPRINT;
  },
  add: async ({ address, user, password }) => {
    if (scene === 'key' && !password) {
      await wait(700);
      throw 'key';
    }
    return change({ mac: { ...mac, address, user }, connected: true });
  },
  connect: async () => {
    if (scene === 'connecting') return never;
    if (scene === 'changed' || scene === 'offline') {
      await wait(700);
      throw scene === 'changed' ? 'changed' : 'unreachable';
    }
    return change({ connected: true });
  },
  wake: async () => {
    if (scene === 'offline') return never;
    return change({ connected: true });
  },
  disconnect: async () => (state = { ...state, connected: false, lost: false }),
  forget: () => change({ mac: null, connected: false }),
  metrics,
  power: () => wait(900),
  list: async (path) => {
    await wait(180);
    const at = path || HOME;
    if (at !== HOME && !at.startsWith(`${HOME}/`)) throw 'permission';
    return { path: at, home: HOME, entries: scene === 'empty' ? [] : inside(at), hidden: 0 };
  },
  makeFolder: async (path, name) => {
    if (inside(path).some((entry) => entry.name === name)) throw 'exists';
    disk.set(path, [...inside(path), folder(name, 0)]);
  },
  rename: async (path, name, next) => {
    if (inside(path).some((entry) => entry.name === next)) throw 'exists';
    disk.set(path, inside(path).map((entry) => (entry.name === name ? { ...entry, name: next } : entry)));
  },
  remove: async (path, name) => {
    disk.set(path, inside(path).filter((entry) => entry.name !== name));
  },
  offer: async () => OFFER,
  send: async (path, _conflict, follow) => {
    await move(OFFER[0].size, follow, OFFER.length);
    const kept = inside(path).filter(({ name }) => !OFFER.some((offer) => offer.name === name));
    disk.set(path, [...kept, ...OFFER.map(({ name, size }) => file(name, size, 0))]);
  },
  receive: async (path, name, follow) => {
    await move(inside(path).find((entry) => entry.name === name)?.size ?? 0, follow);
    return true;
  },
  stopTransfer: async () => {
    stopped = true;
  },
  outsidePick: async () => ({ endpoint: 'maison.example.org:51820', target: mac.address }),
  outsideKeep: async () => change({ mac: { ...mac, outside: 'maison.example.org:51820' } }),
  outsideForget: async () => change({ mac: { ...mac, outside: null } }),
  terminalOpen: async (_columns, count) => {
    await wait(300);
    rows = count;
  },
  terminalRead: async (seen) => {
    if (seen >= version) await new Promise<void>((resolve) => (changed = resolve));
    return frame();
  },
  terminalWrite: async (text) => {
    for (const letter of text) {
      if (letter === '\r') {
        history.push([...prompt, ...plain(typed)]);
        typed = '';
      } else if (letter === '\x7f') typed = typed.slice(0, -1);
      else if (letter >= ' ') typed += letter;
    }
    redraw();
  },
  terminalResize: async (_columns, count) => {
    rows = count;
    redraw();
  },
  terminalScroll: async () => undefined,
  screenStart: async () => {
    await wait(800);
    if (scene === 'companion') throw 'screen-missing';
    return {
      width: 1920,
      height: 1080,
      display: 1,
      displays: [
        { id: 1, width: 1920, height: 1080 },
        { id: 2, width: 2560, height: 1440 },
      ],
    };
  },
  // The page draws a picture itself: see `desktop`.
  screenNext: () => never,
  screenInput: async () => undefined,
  screenStop: async () => undefined,
  screenHelp: async () => undefined,
  fullScreen: async () => undefined,
};

/** Stands for the video of the Mac. */
export const desktop = (canvas: HTMLCanvasElement, width: number, height: number) => {
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext('2d');
  if (!context) return;
  const sky = context.createLinearGradient(0, 0, width, height);
  sky.addColorStop(0, '#22406b');
  sky.addColorStop(0.55, '#6b5b8c');
  sky.addColorStop(1, '#d08c74');
  const box = (color: string, x: number, y: number, w: number, h: number, round: number) => {
    context.fillStyle = color;
    context.beginPath();
    context.roundRect(x, y, w, h, round);
    context.fill();
  };
  context.fillStyle = sky;
  context.fillRect(0, 0, width, height);
  box('rgba(255,255,255,0.22)', 0, 0, width, height * 0.03, 0);
  box('#f4f4f2', width * 0.2, height * 0.16, width * 0.52, height * 0.6, 18);
  box('#e6e6e4', width * 0.2, height * 0.16, width * 0.13, height * 0.6, 18);
  ['#ff5f57', '#febc2e', '#28c840'].forEach((color, index) =>
    box(color, width * 0.212 + index * 30, height * 0.18, 18, 18, 9),
  );
  for (let line = 0; line < 9; line += 1) {
    box('#d4d4d1', width * 0.36, height * (0.25 + line * 0.05), width * (0.3 - (line % 3) * 0.05), 14, 7);
  }
  box('rgba(255,255,255,0.28)', width * 0.3, height * 0.895, width * 0.4, height * 0.08, 28);
  for (let app = 0; app < 9; app += 1) {
    box(`hsl(${app * 40} 55% 62%)`, width * (0.312 + app * 0.0425), height * 0.908, height * 0.055, height * 0.055, 16);
  }
};
