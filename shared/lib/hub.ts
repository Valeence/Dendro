// The link between a page and Dendro. The same calls work in Dendro itself and in its modules,
// where they are relayed by the Rust crate in `link/`.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { listen } from '@tauri-apps/api/event';
import { sweepLanguage } from './languageSweep';
import { invoke, isTauri } from './native';

export type Language = 'fr' | 'en';

export interface Tab {
  id: string;
  fr: string;
  en: string;
}

export interface BrightnessState {
  /** From 10 to 100. 100 leaves the screen as it is. */
  level: number;
  on: boolean;
  resume: boolean;
}

/** Everything the common bar displays. Dendro owns it. */
export interface HubState {
  language: Language;
  startup: boolean;
  update: boolean;
  brightness: BrightnessState;
  tabs: Tab[];
}

const query = new URLSearchParams(typeof location === 'undefined' ? '' : location.search);

/** The modules there are, for `?tabs=` below. */
const known: Tab[] = [
  { id: 'capture', fr: 'Capture', en: 'Capture' },
  { id: 'windows', fr: 'Fenêtres', en: 'Windows' },
  { id: 'pc', fr: 'Mon PC', en: 'My PC' },
  { id: 'components', fr: 'Composants', en: 'Components' },
  { id: 'devices', fr: 'Périphériques', en: 'Devices' },
  { id: 'remote', fr: 'Accès distant', en: 'Remote access' },
];
const tabs = query.get('tabs')?.split(',');

/** State shown in a browser, where there is no Dendro to ask. `?lang=en` and `?tabs=capture` change it. */
const preview: HubState = {
  language: query.get('lang') === 'en' ? 'en' : 'fr',
  startup: true,
  update: query.has('update'),
  brightness: { level: 80, on: true, resume: true },
  tabs: known.filter(({ id }) => !tabs || tabs.includes(id)),
};
const previewListeners = new Set<(state: HubState) => void>();
let previewState = preview;
const changePreview = (patch: Partial<HubState>) => {
  previewState = { ...previewState, ...patch };
  previewListeners.forEach((listener) => listener(previewState));
};

const call = (command: string, args?: Record<string, unknown>) => {
  if (isTauri) void invoke(command, args).catch((error) => console.warn(command, error));
};

export const hub = {
  /** The page is ready to be shown. Call it once, after `useHub` has returned a state. */
  ready: () => call('hub_ready'),
  /** Work in progress that quitting or updating would lose. */
  busy: (busy: boolean) => call('hub_busy', { busy }),
  /** Opens a module, or `modules`, `updates` or `preferences`. */
  open: (route: string) => call('hub_open', { route }),
  /** Hides the other windows of Dendro before a capture. Resolves to whether one was visible. Modules only. */
  stepAside: () => (isTauri ? invoke<boolean>('hub_step_aside').catch(() => false) : Promise.resolve(false)),
  /** Shows again the window hidden by `stepAside`, when a capture is cancelled. Modules only. */
  stepBack: () => call('hub_step_back'),
  brightness: (change: Partial<BrightnessState>) =>
    isTauri ? call('hub_brightness', { change }) : changePreview({ brightness: { ...previewState.brightness, ...change } }),
  language: (language: Language) => (isTauri ? call('hub_language', { language }) : changePreview({ language })),
  startup: (on: boolean) => (isTauri ? call('hub_startup', { on }) : changePreview({ startup: on })),
};

/** The current state, or null until Dendro has answered. */
export const useHub = (): HubState | null => {
  const [state, setState] = useState<HubState | null>(isTauri ? null : previewState);
  const shown = useRef(state);
  useEffect(() => {
    const show = (next: HubState) => {
      const translated = shown.current && shown.current.language !== next.language;
      shown.current = next;
      if (translated) sweepLanguage(next.language, () => setState(next));
      else setState(next);
    };
    if (!isTauri) {
      previewListeners.add(show);
      return () => void previewListeners.delete(show);
    }
    let live = true;
    const events = listen<HubState>('hub-state', ({ payload }) => show(payload));
    // Listen first, so a change made while the state is being read is not missed.
    void events
      .then(() => invoke<HubState>('hub_state'))
      .then((first) => {
        if (live && !shown.current) show(first);
      })
      .catch((error) => console.warn('hub_state', error));
    return () => {
      live = false;
      void events.then((stop) => stop()).catch(() => undefined);
    };
  }, []);
  useEffect(() => {
    if (state) document.documentElement.lang = state.language;
  }, [state?.language]);
  return state;
};

export interface Arrival {
  /** Tab or page shown until now, or null when no window was visible. */
  from: string | null;
  /** Page to open. Only Dendro has several. */
  route: string | null;
}

/**
 * Follows the window as it replaces another one and is replaced. The page is cleared when its
 * window leaves (`data-away` on the root element, see `bar.css`). When it comes back, `prepare`
 * puts it in the state it starts from, then `enter` runs as its entrance plays.
 */
export const useArrivals = (prepare: (arrival: Arrival) => void, enter: () => void) => {
  const latest = useRef({ prepare, enter });
  latest.current = { prepare, enter };
  useLayoutEffect(() => {
    if (!isTauri) return undefined;
    const root = document.documentElement;
    const clear = () => {
      if (root.dataset.away === undefined) return;
      delete root.dataset.away;
      latest.current.enter();
    };
    root.dataset.away = '';
    let timer = 0;
    const clearIn = (delay: number) => {
      window.clearTimeout(timer);
      timer = window.setTimeout(clear, delay);
    };
    const events = [
      listen('hub-leave', () => {
        window.clearTimeout(timer);
        root.dataset.away = '';
      }),
      listen<Arrival>('hub-arrive', ({ payload }) => {
        latest.current.prepare(payload);
        // The starting state has to be laid out first, or the browser would merge it with the next.
        void root.offsetWidth;
        requestAnimationFrame(clear);
        // A window that appears behind another one may not be drawn yet.
        clearIn(100);
      }),
    ];
    // Never leave a visible window empty, even if a message was missed.
    const onFocus = () => clearIn(250);
    window.addEventListener('focus', onFocus);
    return () => {
      window.removeEventListener('focus', onFocus);
      events.forEach((event) => void event.then((stop) => stop()).catch(() => undefined));
    };
  }, []);
};

/**
 * Whether the window is on screen. A page mounts its view again when it comes back, so its entrance
 * plays, and `onLeave` stops what should not go on out of sight.
 */
export const usePresence = (onLeave?: () => void) => {
  const [present, setPresent] = useState(!isTauri);
  const leave = useRef(onLeave);
  leave.current = onLeave;
  useEffect(() => {
    if (!isTauri) return undefined;
    const events = [
      listen('hub-leave', () => {
        leave.current?.();
        setPresent(false);
      }),
      // At once, so the page is there when the bar lets it in.
      listen('hub-arrive', () => flushSync(() => setPresent(true))),
    ];
    // As in `useArrivals`, never leave a visible window empty.
    const onFocus = () => window.setTimeout(() => setPresent(true), 250);
    window.addEventListener('focus', onFocus);
    return () => {
      window.removeEventListener('focus', onFocus);
      events.forEach((event) => void event.then((stop) => stop()).catch(() => undefined));
    };
  }, []);
  return present;
};
