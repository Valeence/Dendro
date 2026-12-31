// What the settings can be, and how to compare them.
import { clamp } from '@dendro/lib/util';
import type { Band, Click, HeadsetReading, HeadsetTune, MouseReading, MouseTune, Profile, Sensor } from './devices';

/** The rates a mouse can have, in the order of the bits of `speeds`. */
const HZ = [125, 250, 500, 1000, 2000, 4000, 8000];
export const NO_SHIFT = 255;
export const DPI = [100, 48000] as const;

/** Compares two settings, which only hold numbers, words and lists. */
export const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** 0 with the cable, 1 without: the place of the link in the rates. */
export const linkOf = ({ wireless }: MouseReading) => (wireless ? 1 : 0);
export const ratesOf = ({ speeds }: MouseReading, link: number) => HZ.filter((_, bit) => speeds[link] & (1 << bit));

/** The sensitivity the sensor accepts that is the closest to `wanted`. */
export const nearestDpi = (grid: number[], wanted: number): number =>
  grid.reduce((best, dpi) => (Math.abs(dpi - wanted) < Math.abs(best - wanted) ? dpi : best), grid[0]);

/** The place of a value on a slider where each doubling takes the same room, from 0 to 1000. */
export const toScale = (value: number, [min, max]: readonly [number, number]) =>
  Math.round((Math.log(clamp(value, min, max) / min) / Math.log(max / min)) * 1000);
export const fromScale = (place: number, [min, max]: readonly [number, number]) => min * (max / min) ** (place / 1000);
/** The whole number for a new place on the slider. At the low end, one step is less than one unit. */
export const slide = (now: number, place: number, range: readonly [number, number]) => {
  const next = Math.round(fromScale(place, range));
  return next === now ? clamp(now + Math.sign(place - toScale(now, range)), ...range) : next;
};

export const sensorOf = (sensor: Sensor, dpi: number, axis: 'x' | 'y' | 'both'): Sensor =>
  axis === 'both' ? { ...sensor, x: dpi, y: dpi } : { ...sensor, [axis]: dpi };

/** Only the rate of the link in use can be changed: the other one stays as it was read. */
export const wantedMouse = (reading: MouseReading, tune: MouseTune): MouseTune => {
  const link = linkOf(reading);
  const rate: MouseTune['rate'] = [...reading.tune.rate];
  if (ratesOf(reading, link).includes(tune.rate[link])) rate[link] = tune.rate[link];
  return { ...tune, rate };
};

/** A setting the profile or the base does not have is left alone, and so is the volume. */
export const wantedHeadset = ({ tune: now }: HeadsetReading, tune: HeadsetTune): HeadsetTune => {
  const pick = <T>(current: T | null, wanted: T | null) => (current === null ? null : (wanted ?? current));
  return {
    volume: now.volume,
    side: pick(now.side, tune.side),
    light: pick(now.light, tune.light),
    gate: pick(now.gate, tune.gate),
    eq: [pick(now.eq[0], tune.eq[0]), pick(now.eq[1], tune.eq[1])],
    mixer: pick(now.mixer, tune.mixer),
  };
};

// --- Clicks ---

export type Feel = 'fast' | 'balanced' | 'firm';
export const FEELS: Record<Feel, Click> = {
  fast: { point: 1, enabled: true, rapid: 1, force: 5 },
  balanced: { point: 5, enabled: false, rapid: 2, force: 3 },
  firm: { point: 8, enabled: false, rapid: 3, force: 1 },
};
export const feelOf = (click: Click) =>
  (Object.keys(FEELS) as Feel[]).find(
    (feel) =>
      FEELS[feel].point === click.point &&
      FEELS[feel].force === click.force &&
      FEELS[feel].enabled === click.enabled &&
      (!click.enabled || FEELS[feel].rapid === click.rapid),
  );

// --- Equaliser ---

export const MIC = 0;
export const HEAD = 1;
/** The steps of a gain in one decibel, and its limit. */
export const DB = 20;
export const GAIN = 120;
export const Q = [1, 255] as const;
export const HERTZ = [20, 20000] as const;

const FLAT = [
  [80, 150, 250, 400, 800, 1500, 2500, 5000, 10000, 19000],
  [20, 50, 125, 250, 500, 1000, 2500, 5000, 10000, 20000],
];
export type Shape = 'flat' | 'precise' | 'music' | 'voice' | 'clear' | 'warm' | 'chat';
/** In decibels, for the microphone then the headset. */
const SHAPES: Array<Partial<Record<Shape, number[]>>> = [
  {
    flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    clear: [-5, -3, -2, 0, 0, 2, 3, 0, -1, -2],
    warm: [-2, 1, 2, 1, 0, -1, 1, 1, 0, -2],
    chat: [-6, -4, -1, 0, 1, 2, 1, -1, -2, -4],
  },
  {
    flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    precise: [-4, -3, -2, -1, 0, 1, 3, 2, 1, 0],
    music: [2, 3, 2, 0, -1, 0, 1, 2, 2, 1],
    voice: [0, 0, -2, -1, 1, 2, 2, 1, 0, -1],
  },
];
export const shapesOf = (side: number) => Object.keys(SHAPES[side]) as Shape[];
export const curveOf = (side: number, shape: Shape): Band[] =>
  FLAT[side].map((hz, band) => ({ hz, q: 22, gain: (SHAPES[side][shape]?.[band] ?? 0) * DB }));
export const shapeOf = (side: number, curve: Band[]) =>
  shapesOf(side).find((shape) => same(curveOf(side, shape), curve));

// --- Profiles ---

/** The first name of the form « Profil 3 » nobody has. */
export const freeName = (word: string, profiles: Profile[]) => {
  let count = profiles.length + 1;
  while (profiles.some(({ name }) => name.toLowerCase() === `${word} ${count}`.toLowerCase())) count += 1;
  return `${word} ${count}`;
};
