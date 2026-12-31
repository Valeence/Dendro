// What the page asks of the Rust side. It never receives a key nor a path of this PC.
import { Channel } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke, isTauri } from '@dendro/lib/native';
import type { Input } from './input';
import { preview } from './preview';

export interface Mac {
  /** Empty until the Mac has said it. */
  name: string;
  address: string;
  user: string;
  fingerprint: string;
  /** Whether this PC knows how to wake it. */
  wakes: boolean;
  /** Where it is reached from outside, or null. */
  outside: string | null;
}

export interface State {
  mac: Mac | null;
  connected: boolean;
  /** The connection goes through WireGuard. */
  outside: boolean;
  /** The connection ended without anybody asking for it. */
  lost: boolean;
}

/** What could not be read is null. */
export interface Metrics {
  os: string;
  name: string;
  chip: string;
  cores: number | null;
  uptime: number | null;
  cpu: number | null;
  ram: number | null;
  used: number | null;
  disk: number | null;
  free: number | null;
  battery: { level: number; charging: boolean } | null;
}

export interface Entry {
  name: string;
  folder: boolean;
  /** Neither a file nor a folder. */
  other: boolean;
  size: number | null;
  /** In seconds. */
  modified: number | null;
}

export interface Listing {
  path: string;
  home: string;
  entries: Entry[];
  /** How many were left out. */
  hidden: number;
}

export interface Offer {
  name: string;
  size: number;
  /** The folder already has one of that name. */
  taken: boolean;
}

export interface Progress {
  file: number;
  done: number;
  total: number;
}

export interface Run {
  text: string;
  cells: number;
  ink?: string;
  paper?: string;
  bold?: boolean;
  dim?: boolean;
  italic?: boolean;
  underline?: boolean;
}

export interface Frame {
  version: number;
  lines: Array<[number, Run[]]>;
  rows: number;
  cursor: [number, number] | null;
  back: number;
  app_cursor: boolean;
  bracketed_paste: boolean;
  alternate: boolean;
}

export type Quality = 'smooth' | 'sharp';
export interface Picture {
  width: number;
  height: number;
  display: number;
  displays: Array<{ id: number; width: number; height: number }>;
}

export type Power = 'sleep' | 'restart' | 'stop';
export type Conflict = 'refuse' | 'replace' | 'both';
type Follow = (progress: Progress) => void;

const channel = (follow: Follow) => {
  const progress = new Channel<Progress>();
  progress.onmessage = follow;
  return progress;
};

const real = {
  state: () => invoke<State>('remote_state'),
  invite: (french: boolean) => invoke<string>('remote_invite', { french }),
  look: (address: string) => invoke<string>('remote_look', { address }),
  add: (mac: { address: string; user: string; fingerprint: string; password: string | null }) =>
    invoke<State>('remote_add', mac),
  connect: () => invoke<State>('remote_connect'),
  wake: () => invoke<State>('remote_wake'),
  disconnect: () => invoke<State>('remote_disconnect'),
  forget: () => invoke<State>('remote_forget'),
  metrics: () => invoke<Metrics>('remote_metrics'),
  power: (action: Power, password: string) => invoke<void>('remote_power', { action, password }),
  list: (folder: string) => invoke<Listing>('remote_list', { folder }),
  makeFolder: (folder: string, name: string) => invoke<void>('remote_make_folder', { folder, name }),
  rename: (folder: string, name: string, next: string) => invoke<void>('remote_rename', { folder, name, next }),
  remove: (folder: string, name: string) => invoke<void>('remote_delete', { folder, name }),
  offer: (folder: string, dropped: boolean) => invoke<Offer[] | null>('remote_offer', { folder, dropped }),
  send: (folder: string, conflict: Conflict, follow: Follow) =>
    invoke<void>('remote_send', { folder, conflict, progress: channel(follow) }),
  receive: (folder: string, name: string, follow: Follow) =>
    invoke<boolean>('remote_receive', { folder, name, progress: channel(follow) }),
  stopTransfer: () => invoke<void>('remote_transfer_stop'),
  outsidePick: () => invoke<{ endpoint: string; target: string } | null>('remote_outside_pick'),
  outsideKeep: (target: string) => invoke<State>('remote_outside_keep', { target }),
  outsideForget: () => invoke<State>('remote_outside_forget'),
  terminalOpen: (columns: number, rows: number) => invoke<void>('remote_terminal_open', { columns, rows }),
  terminalRead: (seen: number) => invoke<Frame | null>('remote_terminal_read', { seen }),
  terminalWrite: (text: string) => invoke<void>('remote_terminal_write', { text }),
  terminalResize: (columns: number, rows: number) => invoke<void>('remote_terminal_resize', { columns, rows }),
  terminalScroll: (lines: number) => invoke<void>('remote_terminal_scroll', { lines }),
  screenStart: (ticket: number, options: { quality: Quality; control: boolean; display: number }) =>
    invoke<Picture>('remote_screen_start', { ticket, ...options }),
  screenNext: (ticket: number) => invoke<ArrayBuffer>('remote_screen_next', { ticket }),
  screenInput: (ticket: number, inputs: Input[]) => invoke<void>('remote_screen_input', { ticket, inputs }),
  screenStop: (ticket: number) => invoke<void>('remote_screen_stop', { ticket }),
  screenHelp: () => invoke<void>('remote_screen_help'),
  fullScreen: (on: boolean) => getCurrentWindow().setFullscreen(on),
};

export type Remote = typeof real;
export const remote: Remote = isTauri ? real : preview;

const watch = <T,>(event: string, tell: (payload: T) => void) => {
  if (!isTauri) return () => undefined;
  const listening = listen<T>(event, ({ payload }) => tell(payload));
  return () => void listening.then((stop) => stop()).catch(() => undefined);
};
/** Tells what changes without the page asking. */
export const watchState = (tell: (state: State) => void) => watch('remote-state', tell);
/** Files of this PC held over the window, then dropped. */
export const watchDrag = (tell: (step: 'over' | 'out' | 'drop') => void) => watch('remote-drag', tell);
