// A believable PC for the page opened in a browser. `?state=` picks the situation: `off`, `pawnio`,
// `missing`, `starting`, `waiting`, `basic`, `readonly`, `empty`, `conflict`, `error`, `refused` or `loading`.
import { profile, speedAt, type Curve } from './curves';
import type { Commands, Fan, Notice, PcState, Problem, Reading, Sample } from './pc';

const situation = new URLSearchParams(typeof location === 'undefined' ? '' : location.search).get('state') ?? 'on';
const GB = 1024 ** 3;

const reading = (id: string, part: Reading['part'], name: string, rest: Partial<Reading>): Reading => ({
  ...{ id, part, name, temperature: null, load: null, watts: null, mhz: null, rpm: null, used: null, total: null },
  ...rest,
});
const drive = (id: string, name: string, temperature: number, used: number, total: number) =>
  reading(id, 'drive', name, { temperature, load: (100 * used) / total, used: used * GB, total: total * GB });

const all: Reading[] = [
  reading('cpu', 'cpu', 'AMD Ryzen 7 9800X3D 8-Core Processor', { temperature: 54, load: 18, watts: 61, mhz: 5120 }),
  reading('gpu0', 'gpu', 'NVIDIA GeForce RTX 5080', { temperature: 46, load: 9, watts: 68, mhz: 1350, rpm: 890 }),
  reading('memory', 'memory', '', { load: 42, used: 13.4 * GB, total: 32 * GB }),
  drive('drive0', 'Samsung SSD 980 PRO 2TB', 47, 1210, 1863),
  drive('drive1', 'Crucial P3 Plus 1TB', 41, 388, 931),
  reading('board', 'board', 'TUF GAMING B850-PLUS WIFI', {}),
];
/** On a motherboard whose fans cannot be set. */
const other = all.map((item) => (item.part === 'board' ? { ...item, name: 'MSI B650 TOMAHAWK WIFI' } : item));
/** What Windows says without the sensors. */
const some = all.map((item) =>
  item.part === 'cpu' ? { ...item, temperature: null, watts: null, mhz: null } : { ...item, watts: null, mhz: null },
);
const basic = all.slice(0, 4).map((item) => ({ ...item, temperature: null, watts: null, mhz: null, rpm: null }));

const curve = (index: number, kind: Curve['kind']): Curve => {
  const base: Curve = { index, kind, source: 'cpu', points: [40, 50, 65, 82, 100] };
  return { ...base, points: profile('even', base) };
};
const fan = (index: number, name: string, rpm: number, duty: number, kind: Curve['kind'], on = false): Fan => ({
  ...{ index, name, rpm, duty, on, curve: curve(index, kind), locating: false },
});
const fans = [
  fan(0, '', 1080, 60, 'radiator', true),
  fan(1, '', 922, 54, 'fan', true),
  fan(2, '', 780, 47, 'fan'),
  fan(3, '', 0, 60, 'fan'),
  fan(4, '', 760, 50, 'fan'),
  fan(6, '', 2860, 84, 'pump'),
];
const unknown = ['CPU Fan', 'Fan #2', 'Fan #3'].map((name, index) => ({
  ...{ index, name, rpm: 1140 - index * 170, duty: 52 - index * 5, curve: null, on: false, locating: false },
}));

const off: PcState = {
  ...{ readings: some, fans: [], control: 'none', helper: 'off', pawnio: true, graphics: false, waiting: false },
  places: [1, 1, 2, null, 0, 0, 6],
};
const on: PcState = { ...off, readings: all, fans, control: 'ready', helper: 'on', graphics: true };
const states: Record<string, PcState> = {
  on,
  off,
  pawnio: { ...off, pawnio: false },
  missing: { ...off, helper: 'missing' },
  starting: { ...off, helper: 'starting' },
  empty: { ...on, readings: other, fans: [], control: 'none' },
  readonly: { ...on, readings: other, fans: unknown, control: 'none' },
  conflict: { ...on, fans: fans.map((item) => ({ ...item, on: false })), control: 'conflict' },
  basic: { ...off, readings: basic },
  waiting: { ...off, waiting: true },
  refused: off,
};
let state = states[situation] ?? on;

const listeners = new Set<(state: PcState) => void>();
const change = (patch: Partial<PcState>) => {
  state = { ...state, ...patch };
  listeners.forEach((listener) => listener(state));
};
const changeFan = (index: number, patch: Partial<Fan>) =>
  change({ fans: state.fans.map((item) => (item.index === index ? { ...item, ...patch } : item)) });
const later = (delay: number) => new Promise((done) => setTimeout(done, delay));

/** A value that wanders around where it started, the same way at each visit. */
const wander = (value: number, seed: number, second: number, reach: number) =>
  value + reach * (Math.sin(second / 37 + seed) + 0.5 * Math.sin(second / 11 + seed * 3) + 0.15 * Math.sin(second / 2.3 + seed));

export const at = (second: number): PcState => {
  const readings = state.readings.map((item, seed) => ({
    ...item,
    temperature: item.temperature && wander(item.temperature, seed, second, item.part === 'drive' ? 0.6 : 3),
    load: item.load && (item.part === 'drive' ? item.load : Math.max(1, wander(item.load, seed + 1, second, item.part === 'memory' ? 1 : 6))),
    watts: item.watts && wander(item.watts, seed, second, 5),
  }));
  const cpu = readings[0].temperature ?? 50;
  const moving = state.fans.map((item) => {
    const duty = item.locating ? 100 : item.on && item.curve ? speedAt(item.curve.points, cpu) : item.duty;
    const rpm = item.rpm && item.duty && duty ? wander((item.rpm * duty) / item.duty, item.index, second, 6) : item.rpm;
    return { ...item, duty, rpm };
  });
  return { ...state, readings, fans: moving };
};

const refuse = (problem: Problem) => Promise.reject(problem);
let sayNotice: (notice: Notice) => void = () => undefined;

export const preview = {
  watch: (onState: (state: PcState) => void, onNotice: (notice: Notice) => void) => {
    sayNotice = onNotice;
    if (situation === 'loading') return () => undefined;
    const tell = () => onState(at(Date.now() / 1000));
    tell();
    listeners.add(tell);
    const timer = window.setInterval(tell, 1000);
    if (situation === 'error') window.setTimeout(() => onNotice({ problem: 'lost', released: true }), 600);
    return () => {
      listeners.delete(tell);
      window.clearInterval(timer);
    };
  },
  /** The last minutes, so the graph is not empty at first. */
  past: (seconds: number): Sample[] => {
    if (situation === 'loading') return [];
    const now = Date.now();
    return Array.from({ length: seconds }, (_, index) => now - (seconds - index) * 1000).map((time) => ({
      time,
      state: at(time / 1000),
    }));
  },
  commands: {
    connect: async () => {
      change({ helper: 'starting' });
      await later(1500);
      if (situation === 'refused') {
        change({ helper: 'off' });
        sayNotice({ problem: 'refused', released: false });
      } else change({ ...on, waiting: false });
    },
    apply: async (next: Curve) => {
      await later(350);
      if (situation === 'error') return refuse('still');
      const pump = state.fans.some(({ index, rpm }) => index === next.index && (rpm ?? 0) >= 2800);
      if (pump && next.kind !== 'pump') return refuse('protected');
      changeFan(next.index, { curve: next, on: true, locating: false });
      return undefined;
    },
    release: async (index: number) => {
      await later(250);
      changeFan(index, { on: false, locating: false });
    },
    locate: async (index: number) => {
      const before = state.fans.find((item) => item.index === index)?.locating;
      change({ fans: state.fans.map((item) => ({ ...item, locating: item.index === index && !before })) });
      if (!before) void later(5000).then(() => changeFan(index, { locating: false }));
    },
    rename: async (index: number, name: string) => changeFan(index, { name: name.trim() }),
    place: async (place: number, output: number | null) =>
      change({ places: state.places.map((known, at) => (at === place ? output : known)) }),
    pawnio: async () => {
      await later(1200);
      change({ pawnio: true });
    },
  } satisfies Commands,
};
