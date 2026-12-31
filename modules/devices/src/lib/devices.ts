// The devices and their settings, as `src-tauri/src/desk.rs` sends them.
import { invoke, isTauri } from '@dendro/lib/native';
import { preview } from './preview';

export interface Sensor {
  x: number;
  y: number;
  /** The height at which the mouse stops tracking, from 1 to 3. */
  lod: number;
}

export interface Click {
  /** How deep the click happens, from 1 to 10. */
  point: number;
  /** How far the button comes back before the next click, from 1 to 5. */
  rapid: number;
  /** Whether `rapid` is in use. */
  enabled: boolean;
  /** The strength of the haptic feedback, from 0 to 5. */
  force: number;
}

/** Left, then right. */
export type Clicks = [Click, Click];
/** Reports per second, wired then wireless. */
export type Rates = [number, number];

export interface MouseTune {
  sensor: Sensor;
  clicks: Clicks;
  rate: Rates;
  surface: number;
}

export interface MouseReading {
  wireless: boolean;
  battery: number | null;
  charge: number;
  /** Whether the mouse follows its memory rather than the settings sent to it. */
  onboard: boolean;
  /** The memory profile in use, from 1 to 5, when `onboard`. */
  profile: number;
  stage: number;
  tune: MouseTune;
  /** One bit for each rate of `HZ`, wired then wireless. */
  speeds: [number, number];
  /** Every sensitivity the sensor accepts, in order. */
  dpi: number[];
  memory: boolean;
}

export type Mapping = [number, number, number, number];

/** One of the five profiles the mouse keeps itself. */
export interface Bank {
  number: number;
  /** Whether the mouse offers it when it goes from one profile to the next. */
  enabled: boolean;
  default: number;
  /** The place of the sensitivity used while DPI Shift is held, or `NO_SHIFT`. */
  shift: number;
  stages: Array<Sensor | null>;
  rate: Rates;
  clicks: Clicks;
  /** The five buttons, then the same while G-Shift is held. */
  keys: [Mapping[], Mapping[]];
  snap: number;
  /** Ignores small moves of the wheel, in tens of milliseconds. */
  wheel: number;
  standby: number;
  sleep: number;
}

export interface Memory {
  /** The bytes the mouse holds. Sent back as they are, so nothing is written over a change. */
  image: unknown;
  banks: Array<Bank | null>;
  /** Each profile as it was before its last write. */
  previous: Array<Bank | null>;
}

export interface Band {
  hz: number;
  /** 32 is a Q of 1. */
  q: number;
  /** In steps of 0.05 dB. */
  gain: number;
}

export interface Channel {
  /** From 0 to 32. */
  level: number;
  mute: boolean;
}

/** A setting is null when the base did not give it: it is then left alone. */
export interface HeadsetTune {
  volume: number | null;
  side: number | null;
  light: number | null;
  gate: number | null;
  /** Microphone, then headset. */
  eq: [Band[] | null, Band[] | null];
  /** The stream port, then the microphone, the game, Bluetooth and the voices. */
  mixer: Channel[] | null;
}

export interface HeadsetReading {
  battery: number | null;
  docked: boolean;
  /** The balance between the game and the voices, from 0 to 12. Set on the headset. */
  mix: number | null;
  tune: HeadsetTune;
}

export interface Value {
  level: number;
  muted: boolean;
}

/** Game, voices, microphone and stream. Null when Windows does not show it. */
export type Levels = Array<Value | null>;

export interface Profile {
  name: string;
  mouse: MouseTune | null;
  headset: HeadsetTune | null;
}

export type Problem =
  | 'gone'
  | 'slow'
  | 'inventory'
  | 'asleep'
  | 'otherModel'
  | 'twoMice'
  | 'twoBases'
  | 'noBase'
  | 'unexpected'
  | 'refused'
  | 'invalid'
  | 'changed'
  | 'restored'
  | 'partial'
  | 'conflict'
  | 'unchecked'
  | 'memoryUnknown'
  | 'memoryPartial'
  | 'memorySame'
  | 'tooSoon'
  | 'lowBattery'
  | 'backup'
  | 'leftClick'
  | 'lastProfile'
  | 'activeProfile'
  | 'delays'
  | 'noChannels'
  | 'channelRefused'
  | 'ioCenter'
  | 'name'
  | 'nameTaken'
  | 'tooMany'
  | 'profiles'
  | 'badFile';

/** Neither a reading nor a problem when the device is not plugged in. */
export interface Found<T> {
  reading: T | null;
  problem: Problem | null;
}

export interface Devices {
  mouse: Found<MouseReading>;
  headset: Found<HeadsetReading>;
  levels: Levels;
  /** Why nothing can be written, if so. */
  blocked: 'conflict' | 'unchecked' | null;
}

export interface Setup {
  profiles: Profile[];
  /** The codes of the letters A to Z on this keyboard. */
  letters: number[];
  ioCenter: boolean;
}

const call = <T>(command: string, args?: Record<string, unknown>): Promise<T> =>
  isTauri ? invoke<T>(command, args) : (preview(command, args) as Promise<T>);

/** Each one rejects with a `Problem`. What was shown goes along, so that nothing is written over a change. */
export const desk = {
  setup: () => call<Setup>('devices_setup'),
  read: () => call<Devices>('devices_read'),
  memory: () => call<Memory>('devices_memory'),
  mouse: (shown: MouseReading, wanted: MouseTune) => call<MouseReading>('devices_mouse', { shown, wanted }),
  activate: (shown: MouseReading, image: unknown, place: number) =>
    call<MouseReading>('devices_activate', { shown, image, place }),
  program: (shown: MouseReading, image: unknown, wanted: Bank) =>
    call<null>('devices_program', { shown, image, wanted }),
  headset: (shown: HeadsetTune, wanted: HeadsetTune) => call<HeadsetReading>('devices_headset', { shown, wanted }),
  levels: (shown: Levels, wanted: Levels) => call<Levels>('devices_levels', { shown, wanted }),
  /** Opens IO Center, or its official page when it is not installed. */
  keyboard: () => call<null>('devices_keyboard'),
  save: (profile: Profile, old: string | null) => call<Profile[]>('devices_save', { profile, old }),
  remove: (name: string) => call<Profile[]>('devices_remove', { name }),
  /** Resolves to whether a file was written. */
  export: (name: string) => call<boolean>('devices_export', { name }),
  /** Resolves to null when the user gives up. */
  import: () => call<Profile[] | null>('devices_import'),
};
