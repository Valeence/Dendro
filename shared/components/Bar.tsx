// The bar at the top of every window: Dendro, its modules, the brightness and the settings.
import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { getCurrentWindow } from '@tauri-apps/api/window';
import mark from '../brand/mark-128.png';
import { hub, useArrivals, type Arrival, type HubState } from '../lib/hub';
import { isTauri } from '../lib/native';
import { BrightnessPanel } from './Brightness';
import { IconBrightness, IconClose, IconMinimize, IconModules, IconPreferences, IconUpdates } from './icons';
import { HoverRow, RollingCube } from './ui';

/** Pages of Dendro itself, in the order of the bar. */
export const PAGES = [
  { id: 'modules', fr: 'Modules', en: 'Modules', Icon: IconModules },
  { id: 'updates', fr: 'Mises à jour', en: 'Updates', Icon: IconUpdates },
  { id: 'preferences', fr: 'Préférences', en: 'Preferences', Icon: IconPreferences },
] as const;

interface BarProps {
  state: HubState | null;
  /** Module or page shown by this window. */
  current: string;
  /** Called just before the window appears, with the page to show. Only Dendro has several. */
  onArrive?: (arrival: Arrival) => void;
  /** Called when a module or a page is chosen. */
  onOpen?: (route: string) => void;
}

const inWindow = (action: (window: ReturnType<typeof getCurrentWindow>) => Promise<void>) => {
  if (isTauri) void action(getCurrentWindow()).catch(() => undefined);
};

export const Bar = ({ state, current, onArrive, onOpen = hub.open }: BarProps) => {
  const bar = useRef<HTMLElement | null>(null);
  const sun = useRef<HTMLButtonElement | null>(null);
  const [panel, setPanel] = useState(false);
  // While the window takes the place of another one, the bar starts as it was in that one.
  const [from, setFrom] = useState<string | null>(null);
  const lit = from ?? current;

  useArrivals(
    (arrival) => {
      // A page asked from the icon near the clock can also find the window on screen already.
      const covered = document.documentElement.dataset.away !== undefined;
      flushSync(() => {
        setPanel(false);
        setFrom(covered ? arrival.from : null);
        onArrive?.(arrival);
      });
    },
    () => setFrom(null),
  );

  // Pages slide in from the side of their tab.
  const last = useRef(lit);
  useLayoutEffect(() => {
    const place = (route: string) =>
      Array.from(bar.current?.querySelectorAll<HTMLElement>('[data-route]') ?? []).findIndex(
        (item) => item.dataset.route === route,
      );
    if (last.current !== lit) {
      document.documentElement.style.setProperty('--dir', place(lit) < place(last.current) ? '-1' : '1');
      last.current = lit;
    }
  }, [lit]);

  // The browser's own menu offers to reload or print the page. It only makes sense for text.
  useEffect(() => {
    const onMenu = (event: MouseEvent) => {
      const field = (event.target as Element).closest('input, textarea');
      if (!field && !window.getSelection()?.toString()) event.preventDefault();
    };
    window.addEventListener('contextmenu', onMenu);
    return () => window.removeEventListener('contextmenu', onMenu);
  }, []);

  const fr = state?.language !== 'en';
  const open = (route: string) => {
    setPanel(false);
    if (route !== current) onOpen(route);
  };
  // The arrows move along the modules and the tools.
  const onKeyDown = (event: React.KeyboardEvent<HTMLElement>) => {
    const items = Array.from(event.currentTarget.querySelectorAll<HTMLElement>('.da-tabs button, .da-tools button'));
    const at = items.indexOf(document.activeElement as HTMLElement);
    const to = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: items.length - 1 }[event.key];
    if (at < 0 || to === undefined) return;
    event.preventDefault();
    items[(to + items.length) % items.length].focus();
  };
  const item = (route: string) => ({
    type: 'button' as const,
    'data-route': route,
    'aria-current': lit === route ? ('page' as const) : undefined,
    onClick: () => open(route),
  });

  return (
    <header className="da-bar" ref={bar} onKeyDown={onKeyDown} data-tauri-drag-region>
      <RollingCube current='[aria-current="page"]' />
      <button type="button" className="dc-mark" onClick={() => open('modules')} aria-label="Dendro · Modules">
        <img src={mark} alt="" draggable={false} />
        <span>Dendro</span>
      </button>
      {state && state.tabs.length > 0 && (
        <HoverRow className="da-tabs" aria-label="Modules">
          {state.tabs.map((tab, index) => {
            const title = fr ? tab.fr : tab.en;
            return (
              <button key={tab.id} {...item(tab.id)} data-label={title} style={{ '--i': index } as React.CSSProperties}>
                <span>{title}</span>
              </button>
            );
          })}
        </HoverRow>
      )}
      <div className="dc-bar__space" data-tauri-drag-region />
      <div className="da-side">
        <HoverRow as="div" className="da-tools">
          <button
            type="button"
            ref={sun}
            className="da-sun"
            data-on={state !== null && state.brightness.on && state.brightness.level < 100}
            aria-haspopup="dialog"
            aria-expanded={panel}
            aria-label={fr ? 'Luminosité' : 'Brightness'}
            title={fr ? 'Luminosité' : 'Brightness'}
            onClick={() => state && setPanel((shown) => !shown)}
          >
            <IconBrightness size={20} />
          </button>
          {PAGES.map(({ id, Icon, ...title }) => {
            const label = fr ? title.fr : title.en;
            return (
              <button key={id} {...item(id)} aria-label={label} title={label}>
                <Icon size={20} />
                {id === 'updates' && state?.update && <i />}
              </button>
            );
          })}
        </HoverRow>
        {state && (
          <BrightnessPanel
            open={panel}
            onClose={() => setPanel(false)}
            anchor={sun}
            value={state.brightness}
            language={state.language}
          />
        )}
      </div>
      <div className="dc-wincontrols">
        <button
          type="button"
          aria-label={fr ? 'Réduire' : 'Minimize'}
          title={fr ? 'Réduire' : 'Minimize'}
          onClick={() => inWindow((window) => window.minimize())}
        >
          <IconMinimize size={17} />
        </button>
        <button
          type="button"
          className="is-close"
          aria-label={fr ? 'Fermer' : 'Close'}
          title={fr ? 'Fermer. Dendro reste près de l’horloge.' : 'Close. Dendro stays next to the clock.'}
          onClick={() => inWindow((window) => window.close())}
        >
          <IconClose size={17} />
        </button>
      </div>
    </header>
  );
};
