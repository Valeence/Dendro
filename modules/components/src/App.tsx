import React, { useCallback, useEffect, useRef, useState } from 'react';
import type { PageProps } from '@dendro/components/ModulePage';
import { useToasts } from '@dendro/components/ModulePage';
import { IconScreen, IconUpdates, IconVolume } from '@dendro/components/icons';
import { BusyCube, TextButton, Toasts } from '@dendro/components/ui';
import { hub } from '@dendro/lib/hub';
import { Drivers } from './Drivers';
import { PartView } from './PartView';
import { IconBoard, IconDisk, IconGraphics, IconMemory, IconNetwork, IconProcessor } from './icons';
import { components, watchComponents, type Hardware, type Problem, type State } from './lib/components';
import { PARTS, describe, summary, type PartId } from './lib/parts';
import { texts, type Texts } from './lib/texts';

const ICONS: Record<PartId, React.ComponentType<{ size?: number }>> = {
  processor: IconProcessor,
  graphics: IconGraphics,
  board: IconBoard,
  memory: IconMemory,
  drives: IconDisk,
  screens: IconScreen,
  network: IconNetwork,
  sound: IconVolume,
};

const delay = (index: number) => ({ '--i': index }) as React.CSSProperties;

export const App = ({ language, present }: PageProps) => {
  const t = texts[language];
  const [state, setState] = useState<State | null>(null);
  const [hardware, setHardware] = useState<Hardware | null>(null);
  const [reading, setReading] = useState(false);
  const [choice, setChoice] = useState<PartId | 'drivers'>('drivers');
  /** The keys of the drivers to install. Kept here while the page shows something else. */
  const [chosen, setChosen] = useState<string[]>([]);
  const { toasts, notify, dismiss } = useToasts();

  /** Runs a command, and says what to do when it is refused. */
  const run = (command: Promise<unknown>) =>
    void command.catch((problem) => notify('warn', t.problems[problem as Problem] ?? t.problems.open));

  const busyReading = useRef(false);
  const read = useCallback(async () => {
    if (busyReading.current) return;
    busyReading.current = true;
    setReading(true);
    await components.hardware().then(setHardware, () => undefined);
    busyReading.current = false;
    setReading(false);
  }, []);

  useEffect(() => watchComponents(setState), []);
  useEffect(() => {
    if (present) void components.state().then(setState);
  }, [present]);
  // Read once, when the page is first seen. « Actualiser » reads again.
  const seen = hardware !== null;
  useEffect(() => {
    if (present && !seen) void read();
  }, [present, seen, read]);

  // Dendro must not close the module while Windows is changing a driver.
  const changing = state?.phase === 'installing' || state?.phase === 'returning';
  useEffect(() => {
    void hub.busy(changing);
  }, [changing]);

  const copy = async () => {
    if (!hardware) return;
    await navigator.clipboard.writeText(summary(hardware, t, language)).then(
      () => notify('ok', t.copied),
      () => notify('warn', t.notCopied),
    );
  };

  if (!present) return null;
  const Icon = choice === 'drivers' ? null : ICONS[choice];
  return (
    <div className="dc-view dm-page dm-split">
      <aside className="dm-side dk-side">
        <h1>{t.title}</h1>
        <nav className="dk-nav">
          <button
            type="button"
            className="dm-item"
            aria-current={choice === 'drivers' || undefined}
            onClick={() => setChoice('drivers')}
          >
            <span className="dk-icon">
              <IconUpdates size={16} />
            </span>
            <span className="dm-item__text">
              <strong>{t.drivers}</strong>
              <small>{state ? status(state, t) : t.reading}</small>
            </span>
            {state && state.phase !== 'idle' && <BusyCube />}
          </button>
          <h2 className="dm-group">{t.mine}</h2>
          {PARTS.map((id, index) => {
            const PartIcon = ICONS[id];
            return (
              <button
                key={id}
                type="button"
                className="dm-item"
                style={delay(index + 1)}
                aria-current={choice === id || undefined}
                onClick={() => setChoice(id)}
              >
                <span className="dk-icon">
                  <PartIcon size={16} />
                </span>
                <span className="dm-item__text">
                  <strong>{t.parts[id]}</strong>
                  <small>{hardware ? describe(id, hardware, t, language).short || t.unknown : t.reading}</small>
                </span>
              </button>
            );
          })}
        </nav>
        <div className="dk-foot">
          <TextButton disabled={!hardware} onClick={copy}>
            {t.copy}
          </TextButton>
          <TextButton disabled={reading || changing} onClick={read}>
            {reading ? t.reading : t.refresh}
          </TextButton>
        </div>
      </aside>
      <section className="dm-main">
        {Icon && choice !== 'drivers'
          ? hardware && (
              <PartView
                key={choice}
                t={t}
                name={t.parts[choice]}
                icon={<Icon size={21} />}
                part={describe(choice, hardware, t, language)}
                onSupport={(maker) => run(components.support(maker, language))}
              />
            )
          : state && (
              <Drivers t={t} language={language} state={state} chosen={chosen} onChoose={setChosen} run={run} />
            )}
      </section>
      <Toasts items={toasts} onDismiss={dismiss} />
    </div>
  );
};

/** What there is to know about the drivers, in a few words. */
const status = ({ phase, found, failure }: State, t: Texts) => {
  if (phase === 'searching') return t.searching;
  if (phase !== 'idle') return t.installing;
  if (failure || found?.partial) return t.toRetry;
  if (!found) return t.idle;
  if (found.restart) return t.toRestart;
  const count = new Set(found.offers.filter((offer) => offer.key).map((offer) => offer.place)).size;
  if (count) return t.toInstall(count);
  return found.offers.length || found.missing.length ? t.nothingHere : t.upToDate;
};
