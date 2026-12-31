// What the pages of Dendro know about modules and updates. `src-tauri/src/store.rs` owns it and
// sends it again after each change.
import { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import type { Language } from '@dendro/lib/hub';
import { invoke, isTauri } from '@dendro/lib/native';

export interface ModuleText {
  title: string;
  /** A few words, shown under the title. */
  tag: string;
  body: string;
}

/**
 * Why something failed.
 *   offline    GitHub could not be reached
 *   signature  the file was not published by Dendro
 *   busy       work in progress would be lost
 *   newer      the module needs a newer Dendro
 *   stopped    the module's program closed by itself, or did not answer
 *   files      a file could not be read or written
 */
export type Problem = 'offline' | 'signature' | 'busy' | 'newer' | 'stopped' | 'files';

export interface ModuleEntry extends Record<Language, ModuleText> {
  id: string;
  /** Version published on GitHub, or null when it is not known. */
  latest: string | null;
  /** Version on this computer, or null. */
  installed: string | null;
  /** Size of the download, in bytes. */
  size: number;
  step: 'download' | 'install' | 'remove' | null;
  /** Progress of the download, from 0 to 1. */
  progress: number;
  problem: Problem | null;
}

export interface Store {
  /** Version of Dendro on this computer. */
  version: string;
  /** Newer version of Dendro, or null. */
  latest: string | null;
  /** Progress of the update of Dendro, from 0 to 1, or null when it is not running. */
  updating: number | null;
  checking: boolean;
  /** Time of the last successful check, in milliseconds, or null. */
  checked: number | null;
  problem: Problem | null;
  /** Published and installed modules, in display order. */
  modules: ModuleEntry[];
}

const query = new URLSearchParams(typeof location === 'undefined' ? '' : location.search);

/** What a browser opens on, where there is no Dendro to ask: `?page=updates`, `?intro`. */
export const previewRoute = query.get('page') ?? 'modules';
export const previewIntro = query.has('intro');

/**
 * The store shown in a browser. `?tabs=` removes the module, `?update` publishes new versions,
 * `?more` adds two modules, `?step=`, `?problem=` and `?module-problem=` take the values above,
 * `?checking`, `?unchecked`, `?updating` and `?empty` show the rarer moments.
 */
const sample = (): Store => {
  const installed = query.get('tabs') !== '';
  const update = query.has('update');
  const text = (title: string, tag: string, body: string): ModuleText => ({ title, tag, body });
  const invented = (id: string, own: string | null, latest: string, size: number, fr: ModuleText, en: ModuleText) => ({
    id,
    latest,
    installed: own,
    size,
    step: null,
    progress: 0,
    problem: null,
    fr,
    en,
  });
  return {
    version: '1.0.0',
    latest: update ? '1.1.0' : null,
    updating: query.has('updating') ? 0.64 : null,
    checking: query.has('checking'),
    checked: query.has('unchecked') ? null : Date.now() - 4 * 60_000,
    problem: query.get('problem') as Problem | null,
    modules: query.has('empty')
      ? []
      : [
          {
            id: 'capture',
            latest: update ? '1.1.0' : '1.0.0',
            installed: installed ? '1.0.0' : null,
            size: 19_400_000,
            step: (query.get('step') as ModuleEntry['step']) ?? null,
            progress: 0.42,
            problem: query.get('module-problem') as Problem | null,
            fr: text(
              'Capture',
              'Images, vidéos et GIF',
              'Capture une zone ou un écran, monte tes vidéos et retrouve chaque fichier grâce à la recherche de texte.',
            ),
            en: text(
              'Capture',
              'Images, videos and GIFs',
              'Capture a region or screen, edit recordings and search the words in any image.',
            ),
          },
          ...(query.has('more')
            ? [
                invented(
                  'notes',
                  '2.3.0',
                  update ? '2.4.0' : '2.3.0',
                  6_100_000,
                  text('Notes', 'Idées et listes', 'Écris une idée sans quitter ce que tu fais et retrouve-la plus tard.'),
                  text('Notes', 'Ideas and lists', 'Write down an idea without leaving what you are doing.'),
                ),
                invented(
                  'sounds',
                  null,
                  '0.9.1',
                  132_000_000,
                  text('Sons', 'Volume de chaque application', 'Règle le volume de chaque application séparément.'),
                  text('Sounds', 'Volume of each app', 'Set the volume of each app separately.'),
                ),
              ]
            : []),
        ],
  };
};

const call = (command: string, args?: Record<string, unknown>) => {
  if (isTauri) void invoke(command, args).catch((error) => console.warn(command, error));
};

/** Requests to `src-tauri/src/store.rs`. Their progress and problems come back in the store. */
export const store = {
  /** Looks for updates and new modules on GitHub. */
  check: () => call('store_check'),
  /** Installs a module or brings it up to date. */
  install: (id: string) => call('module_install', { id }),
  /** Removes a module. What it saved stays on the computer. */
  remove: (id: string) => call('module_remove', { id }),
  /** Starts the program of a module again after `stopped`. */
  restart: (id: string) => call('module_restart', { id }),
  /** Updates Dendro, which closes and opens again. */
  update: () => call('app_update'),
};

/** The current store, or null until Dendro has answered. */
export const useStore = (): Store | null => {
  const [state, setState] = useState<Store | null>(isTauri ? null : sample);
  useEffect(() => {
    if (!isTauri) return undefined;
    let live = true;
    const events = listen<Store>('store', ({ payload }) => setState(payload));
    void events
      .then(() => invoke<Store>('store_state'))
      .then((first) => {
        if (live) setState((current) => current ?? first);
      })
      .catch((error) => console.warn('store_state', error));
    return () => {
      live = false;
      void events.then((stop) => stop()).catch(() => undefined);
    };
  }, []);
  return state;
};
