import { listen } from '@tauri-apps/api/event';
import { invoke, isTauri } from '@dendro/lib/native';
import type { Curve } from './curves';
import { preview } from './preview';

export type Part = 'cpu' | 'gpu' | 'memory' | 'drive' | 'board';

export interface Reading {
  id: string;
  part: Part;
  name: string;
  temperature: number | null;
  /** In percent. */
  load: number | null;
  watts: number | null;
  mhz: number | null;
  rpm: number | null;
  /** In bytes, for the memory and the drives. */
  used: number | null;
  total: number | null;
}

export interface Fan {
  index: number;
  /** Empty until the user gives one, where the fans can be set. */
  name: string;
  rpm: number | null;
  duty: number | null;
  /** Only where the fans can be set. */
  curve: Curve | null;
  on: boolean;
  locating: boolean;
}

export interface PcState {
  readings: Reading[];
  fans: Fan[];
  control: 'none' | 'ready' | 'conflict';
  /** The part that reads the sensors with administrator rights. */
  helper: 'missing' | 'off' | 'starting' | 'on';
  /** Whether the driver it needs is installed. */
  pawnio: boolean;
  /** Whether a curve can follow the graphics card. */
  graphics: boolean;
  /** Whether curves are waiting for the sensors to be read. */
  waiting: boolean;
  /** The output that runs each fan of the tower, in the order of `places` in the texts. */
  places: (number | null)[];
}

export type Problem =
  | 'missing'
  | 'refused'
  | 'start'
  | 'pawnio'
  | 'owner'
  | 'closed'
  | 'stale'
  | 'graphics'
  | 'lost'
  | 'unconfirmed'
  | 'hot'
  | 'conflict'
  | 'restore'
  | 'hardware'
  | 'still'
  | 'protected'
  | 'curve'
  | 'noControl'
  | 'settings';

export interface Notice {
  problem: Problem;
  /** Whether the motherboard has just replaced curves that were running. */
  released: boolean;
}

/** Each one rejects with a `Problem`. The new state arrives by itself. */
const native = {
  connect: () => invoke<void>('pc_connect'),
  apply: (curve: Curve) => invoke<void>('pc_apply', { curve }),
  release: (index: number) => invoke<void>('pc_release', { index }),
  locate: (index: number) => invoke<void>('pc_locate', { index }),
  rename: (index: number, name: string) => invoke<void>('pc_rename', { index, name }),
  place: (place: number, output: number | null) => invoke<void>('pc_place', { place, output }),
  pawnio: () => invoke<void>('pc_pawnio'),
};
export type Commands = typeof native;
export const pc: Commands = isTauri ? native : preview.commands;

/** Calls back with the state every second, and with what goes wrong away from the page. */
export const watchPc = (onState: (state: PcState) => void, onNotice: (notice: Notice) => void) => {
  if (!isTauri) return preview.watch(onState, onNotice);
  const events = [
    listen<PcState>('pc-state', ({ payload }) => onState(payload)),
    listen<Notice>('pc-notice', ({ payload }) => onNotice(payload)),
  ];
  void invoke<PcState>('pc_state').then(onState, () => undefined);
  return () => events.forEach((event) => void event.then((stop) => stop()).catch(() => undefined));
};

/** What was read at a given time. */
export interface Sample {
  time: number;
  state: PcState;
}
export const HISTORY = 5 * 60;
export const past = (): Sample[] => (isTauri ? [] : preview.past(HISTORY));

/** Processors carry more than their name. */
export const plainName = (name: string) =>
  name
    .replace(/\((r|tm|c)\)/gi, '')
    .replace(/\s(\d+-core processor|cpu|processor|with radeon.*|@.*)(?=\s|$).*/i, '')
    .replace(/\s+/g, ' ')
    .trim();
