import { useCallback, useEffect, useRef, useState } from 'react';
import { Bar, PAGES } from '@dendro/components/Bar';
import { CubeStage, Intro, type FormName } from '@dendro/components/CubeStage';
import { cx } from '@dendro/components/ui';
import { hub, useHub, type Arrival } from '@dendro/lib/hub';
import { prefersReducedMotion } from '@dendro/lib/util';
import { previewIntro, previewRoute, useStore } from './lib/store';
import { useUpdateAll } from './lib/updates';
import { Modules } from './pages/Modules';
import { Preferences } from './pages/Preferences';
import { Updates } from './pages/Updates';
import { Waiting } from './pages/Waiting';

/** The shape beside each page. A module without one of its own is a cube. */
const FORMS: Record<string, FormName> = { updates: 'cloud', preferences: 'mascot', capture: 'camera' };

export const App = () => {
  const state = useHub();
  const store = useStore();
  const all = useUpdateAll(store);
  const [route, setRoute] = useState(previewRoute);
  /** The module chosen in the list, or null until one is. */
  const [chosen, setChosen] = useState<string | null>(null);
  const [intro, setIntro] = useState(previewIntro);
  const [revealed, setRevealed] = useState(!previewIntro);

  const ready = state !== null && store !== null;
  useEffect(() => {
    // The page would move if its font came after the window.
    if (ready) void document.fonts.load('14px Archivo').finally(hub.ready);
  }, [ready]);

  const arrived = useRef(false);
  const onArrive = ({ from, route: asked }: Arrival) => {
    if (asked) setRoute(asked);
    // Dendro introduces itself once, and never between two modules.
    if (!arrived.current && from === null && !prefersReducedMotion()) {
      setIntro(true);
      setRevealed(false);
    }
    arrived.current = true;
  };
  const open = useCallback((next: string) => {
    setRoute(next);
    hub.open(next);
  }, []);

  const isPage = PAGES.some(({ id }) => id === route);
  // The program of a module draws its own window. This one only fills in until it is there.
  const awaited = isPage ? undefined : store?.modules.find((entry) => entry.id === route && entry.installed);
  const page = isPage || awaited ? route : 'modules';
  const selected = store?.modules.find((entry) => entry.id === chosen) ?? store?.modules[0];
  const known = selected && (chosen || selected.installed || selected.step);
  const form = awaited ? 'cube' : page !== 'modules' ? FORMS[page] : known ? (FORMS[selected.id] ?? 'cube') : 'mascot';

  return (
    <>
      <div className={cx('da-window', intro && revealed && 'is-revealed')}>
        <Bar state={state} current={page} onArrive={onArrive} onOpen={open} />
        <main className="da-body">
          {state && store && revealed && (
            <>
              <CubeStage className="hub-stage" form={form} flash={state.tabs.length} />
              <div key={page} className="dc-view hub-page">
                {awaited ? (
                  <Waiting entry={awaited} language={state.language} onOpen={open} />
                ) : page === 'updates' ? (
                  <Updates state={store} language={state.language} all={all} />
                ) : page === 'preferences' ? (
                  <Preferences state={state} version={store.version} />
                ) : (
                  <Modules
                    state={store}
                    language={state.language}
                    selected={selected}
                    onSelect={setChosen}
                    onOpen={open}
                  />
                )}
              </div>
            </>
          )}
        </main>
      </div>
      {intro && <Intro pace="short" onReveal={() => setRevealed(true)} onDone={() => setIntro(false)} />}
    </>
  );
};
