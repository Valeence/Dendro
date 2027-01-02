// The PC and its drivers, as `src-tauri/src/keeper.rs` sends them.
import { listen } from '@tauri-apps/api/event';
import { invoke, isTauri } from '@dendro/lib/native';
import { preview } from './preview';

/** What a driver says about itself. Any text may be empty. */
export interface Card {
  name: string;
  provider: string;
  version: string;
  /** Such as `2026-11-03`. */
  date: string;
  memory: number | null;
  /** Which maker has a support page. */
  support: string | null;
}

export type DriveKind = 'nvme' | 'ssd' | 'disk' | 'usb' | 'other';

export interface Hardware {
  processor: { name: string; cores: number; threads: number; megahertz: number };
  graphics: Card[];
  board: {
    maker: string;
    model: string;
    system: string;
    bios: string;
    biosDate: string;
    support: string | null;
    /** Whether Dendro can look for the latest version of its BIOS. */
    updates: boolean;
    /** Whether Windows can restart into the BIOS. */
    uefi: boolean;
    /** Whether BitLocker may ask for its recovery key after a change to the BIOS. */
    encrypted: boolean;
  };
  memory: {
    total: number;
    modules: { size: number; kind: string; speed: number; maker: string; part: string }[];
    slots: number;
  };
  drives: { name: string; size: number; kind: DriveKind }[];
  screens: { name: string; width: number; height: number; refresh: number }[];
  network: Card[];
  sound: Card[];
}

export type Reason =
  | 'absent'
  | 'uncertain'
  | 'firmware'
  | 'beta'
  | 'license'
  | 'assisted'
  | 'sensitive'
  | 'older'
  | 'problem';

export interface Offer {
  /** Empty when it cannot be installed from here. */
  key: string;
  title: string;
  device: string;
  /** Two offers with the same number are for the same device, which takes only one of them. */
  place: number | null;
  maker: string;
  /** Null when it comes from Windows Update. */
  site: string | null;
  from: string;
  to: string;
  optional: boolean;
  reason: Reason | null;
}

/** What is known of the driver of a component, from those who make it. */
export interface Component {
  part: 'graphics' | 'chipset' | 'ethernet' | 'wifi' | 'bluetooth' | 'sound' | 'video';
  name: string;
  /** The same number as in an offer means the same device. */
  place: number | null;
  /** Which maker was asked, or where to look. */
  site: string | null;
  from: string;
  to: string;
  date: string;
  /**
   * `latest` is a version that cannot be compared, `silent` a site that did not answer, `look` a site
   * Dendro cannot read, and `windows` a component only Windows Update was asked about.
   */
  standing: 'current' | 'newer' | 'latest' | 'silent' | 'look' | 'windows';
  /** Whether there is a page to open. */
  page: boolean;
}

export interface Found {
  offers: Offer[];
  components: Component[];
  /** Devices without a driver, for which there is nothing to install. */
  missing: string[];
  partial: boolean;
  restart: boolean;
}

export type Step = 'permission' | 'checking' | 'backup' | 'download' | 'install';
export type Kind = 'install' | 'return';
export type Status =
  | 'done'
  | 'declined'
  | 'game'
  | 'changed'
  | 'backup'
  | 'download'
  | 'installation'
  | 'busy'
  | 'admin'
  | 'search'
  | 'lost'
  | 'restart'
  | 'noPrevious'
  | 'return';
export type Cause = 'service' | 'connection' | 'busy' | 'devices' | 'other';

export interface Installed {
  key: string;
  name: string;
  provider: string;
  version: string;
  date: string;
}

export interface Entry {
  /** Seconds since 1970. */
  at: number;
  kind: Kind;
  name: string;
  from: string;
  to: string;
  /** Null for a driver that was not started, because an earlier one stopped the operation. */
  outcome: Status | null;
  /** Names the folder that holds the drivers from before. */
  backup: string | null;
  restart: boolean;
}

export interface Outcome {
  kind: Kind;
  status: Status;
  done: number;
  of: number;
  restart: boolean;
}

export interface State {
  phase: 'idle' | 'searching' | 'installing' | 'returning';
  /** `of` is 0 while the step is about all the drivers at once. */
  progress: { step: Step; at: number; of: number } | null;
  /** Null until a search, and again once something was installed. */
  found: Found | null;
  /** Windows Update did not answer. What the makers answered may still be in `found`. */
  failure: { cause: Cause; code: number } | null;
  installed: Installed[];
  /** The latest first. */
  history: Entry[];
  outcome: Outcome | null;
}

/** The latest version of the BIOS. */
export interface Published {
  version: string;
  date: string;
  /** How it compares with the installed one. */
  standing: 'newer' | 'same' | 'older' | 'unknown';
}

/** A drive the BIOS can read a file from. */
export interface Place {
  letter: string;
  kind: 'usb' | 'nvme';
  /** Often empty. */
  name: string;
  free: number;
}

export type Problem =
  | 'busy'
  | 'changed'
  | 'open'
  | 'offline'
  | 'catalogue'
  | 'outdated'
  | 'damaged'
  | 'gone'
  | 'space'
  | 'exists'
  | 'copy'
  | 'game'
  | 'declined'
  | 'restart';

/** How many drivers can be installed at once. */
export const MOST = 8;

/** Calls `onState` whenever the drivers change, until the returned function is called. */
export const watchComponents = (onState: (state: State) => void): (() => void) => {
  if (!isTauri) return preview.watch(onState);
  const stop = listen<State>('components-state', (event) => onState(event.payload));
  return () => void stop.then((end) => end());
};

/** Each one rejects with a `Problem`. Those about drivers end at once, and the state tells the rest. */
export const components = isTauri
  ? {
      state: () => invoke<State>('components_state'),
      hardware: () => invoke<Hardware>('components_hardware'),
      search: () => invoke<void>('components_search'),
      install: (keys: string[]) => invoke<void>('components_install', { keys }),
      goBack: (key: string) => invoke<void>('components_return', { key }),
      openBackup: (folder: string) => invoke<void>('components_open_backup', { folder }),
      support: (maker: string, language: string) => invoke<void>('components_support', { maker, language }),
      page: (index: number, language: string) => invoke<void>('components_page', { index, language }),
      biosSearch: () => invoke<Published>('components_bios_search'),
      biosPlaces: () => invoke<Place[]>('components_bios_places'),
      biosPrepare: (version: string, letter: string) => invoke<void>('components_bios_prepare', { version, letter }),
      biosRestart: () => invoke<void>('components_bios_restart'),
    }
  : preview.commands;
