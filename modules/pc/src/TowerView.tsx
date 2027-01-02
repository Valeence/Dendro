import React, { useEffect, useRef, useState } from 'react';
import { Button, cx } from '@dendro/components/ui';
import { canLocate } from './FanView';
import { fanName, turns } from './Side';
import { PUMP_OUTPUT } from './lib/curves';
import { figure, mainMeasure } from './lib/format';
import { pc, type Fan, type PcState, type Reading } from './lib/pc';
import type { Texts } from './lib/texts';
import { PUMP_PLACE, TARGETS, TowerScene, type Target, type TowerPart } from './tower/scene';

/** The tower is the one of this motherboard, the only one whose fans can be set. */
export const hasTower = ({ readings }: PcState) =>
  readings.some(({ part, name }) => part === 'board' && /\bTUF GAMING B850-PLUS WIFI\b/i.test(name));

/** The names of the places that share an output. */
export const placesOf = (t: Texts, { places }: PcState, output: number) =>
  t.places.filter((_, place) => places[place] === output).join(', ');

/** What the tower shows of a part. Processors can have graphics of their own. */
const readingOf = ({ readings }: PcState, part: TowerPart): Reading | undefined => {
  const found = readings.filter((item) => item.part === part && mainMeasure(item));
  return (part === 'gpu' && found.find(({ name }) => /geforce/i.test(name))) || found[0];
};

interface TowerViewProps {
  t: Texts;
  state: PcState;
  shown: boolean;
  /** The fan whose output is being chosen. */
  place: number | null;
  onPlace: (place: number | null) => void;
  /** Opens a reading, or the curve of a fan. */
  onOpen: (choice: string | number) => void;
  onConnect: () => void;
  run: (action: Promise<void>) => Promise<boolean>;
}

/** The PC in 3D: a click on a fan opens its curve. */
export const TowerView = ({ t, state, shown, place, onPlace, onOpen, onConnect, run }: TowerViewProps) => {
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const labels = useRef(new Map<Target, HTMLButtonElement>());
  const scene = useRef<TowerScene | null>(null);
  const [failed, setFailed] = useState(false);
  // A canvas whose graphics driver restarted cannot be drawn on again.
  const [attempt, setAttempt] = useState(0);
  const [over, setOver] = useState<Target | null>(null);
  const [focused, setFocused] = useState<Target | null>(null);
  const [held, setHeld] = useState(false);

  const fanAt = (at: number): Fan | undefined => state.fans.find(({ index }) => index === state.places[at]);
  const duties = state.places.map((_, at) => {
    const fan = fanAt(at);
    return fan && (fan.rpm ?? 0) > 0 ? fan.duty : null;
  });

  useEffect(() => {
    const surface = canvas.current;
    if (!surface) return undefined;
    let tower: TowerScene;
    try {
      tower = new TowerScene(surface);
    } catch {
      setFailed(true);
      return undefined;
    }
    scene.current = tower;
    tower.onDraw = () =>
      labels.current.forEach((label, target) => {
        const [x, y] = tower.place(target);
        label.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px) translate(-50%, -50%)`;
      });
    tower.load().catch((error: unknown) => {
      console.error(error);
      setFailed(true);
    });
    const onRestored = () => setAttempt((value) => value + 1);
    // Without this, the browser never gives it back.
    const onLost = (event: Event) => event.preventDefault();
    surface.addEventListener('webglcontextlost', onLost);
    surface.addEventListener('webglcontextrestored', onRestored);
    return () => {
      surface.removeEventListener('webglcontextlost', onLost);
      surface.removeEventListener('webglcontextrestored', onRestored);
      tower.dispose();
      scene.current = null;
    };
  }, [attempt]);

  const key = duties.join();
  useEffect(() => {
    if (!scene.current) return;
    scene.current.duties = duties;
    scene.current.wake();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, attempt]);
  useEffect(() => {
    scene.current?.run(shown);
    if (!shown) setOver(null);
  }, [shown, attempt]);

  const pointed = focused ?? over;
  const lit = typeof pointed === 'number' ? pointed : place;
  useEffect(() => scene.current?.light(lit), [lit, attempt]);

  const open = (target: Target) => {
    if (typeof target === 'string') {
      const reading = readingOf(state, target);
      if (reading) onOpen(reading.id);
      return;
    }
    const fan = fanAt(target);
    // Once one is being linked, a click goes to the next one, to link them in a row.
    if (fan && place === null) onOpen(fan.index);
    else onPlace(target);
  };
  const pointer = usePointer(scene, setOver, setHeld, (target) => (target === null ? onPlace(null) : open(target)));

  const says = (target: Target): [string, string] | null => {
    if (typeof target === 'number') {
      const fan = fanAt(target);
      if (!fan) return [t.places[target], state.helper === 'on' ? t.tower.unlinked : ''];
      const { value, unit } = figure(t, 'rpm', fan.rpm ?? 0);
      return [t.places[target], `${value} ${unit}`];
    }
    const reading = readingOf(state, target);
    const measure = reading && mainMeasure(reading);
    if (!measure) return null;
    const { value, unit } = figure(t, measure, reading[measure] ?? 0);
    return [t.parts[target], `${value} ${unit}`];
  };
  const clickable = over !== null && says(over) !== null;

  return (
    <section className="dm-main dp-tower" hidden={!shown}>
      <div className={cx('dp-stage', clickable && 'is-over', held && 'is-held')}>
        {failed ? (
          <p className="dp-tip">{t.tower.failed}</p>
        ) : (
          <>
            <canvas key={attempt} ref={canvas} aria-hidden="true" {...pointer} />
            {TARGETS.map((target) => {
              const words = says(target);
              return (
                words && (
                  <button
                    key={target}
                    ref={(label) => void (label ? labels.current.set(target, label) : labels.current.delete(target))}
                    type="button"
                    className={cx('dp-label', pointed === target && !held && 'is-shown')}
                    onFocus={(event) => event.currentTarget.matches(':focus-visible') && setFocused(target)}
                    onBlur={() => setFocused(null)}
                    onClick={() => open(target)}
                  >
                    {words[0]}
                    {words[1] && <small>{words[1]}</small>}
                  </button>
                )
              );
            })}
          </>
        )}
      </div>
      {place !== null ? (
        <Link
          {...{ t, state, place, onOpen, onConnect, run }}
          fan={fanAt(place)}
        />
      ) : (
        !failed && (
          <footer className="dm-foot dp-hint">{state.helper === 'on' ? t.tower.hint : t.tower.unread}</footer>
        )
      )}
    </section>
  );
};

type LinkProps = Pick<TowerViewProps, 't' | 'state' | 'onOpen' | 'onConnect' | 'run'> & {
  place: number;
  fan: Fan | undefined;
};

/** Says which output of the motherboard runs a fan of the tower. */
const Link = ({ t, state, place, fan, onOpen, onConnect, run }: LinkProps) => {
  const read = state.helper === 'on';
  const starting = state.helper === 'starting';
  // The output of the pump runs nothing else.
  const outputs = state.fans.filter(
    (item) => item === fan || (turns(item) && (place === PUMP_PLACE || item.index !== PUMP_OUTPUT)),
  );
  return (
    <footer className="dm-foot dp-link">
      <div className="dp-link__row">
        <div className="dp-link__text">
          <strong>{t.places[place]}</strong>
          <small>{!read ? t.tower.unread : outputs.length === 0 ? t.noFans : fan ? t.tower.linked : t.tower.choose}</small>
        </div>
        {!read && state.pawnio && state.helper !== 'missing' && (
          <Button variant="primary" busy={starting} onClick={onConnect}>
            {starting ? t.helper.reading : t.helper.read}
          </Button>
        )}
        {fan && canLocate(state, fan) && (
          <Button onClick={() => void run(pc.locate(fan.index))}>{fan.locating ? t.locating : t.locate}</Button>
        )}
        {fan && (
          <Button variant="primary" onClick={() => onOpen(fan.index)}>
            {t.tower.set}
          </Button>
        )}
      </div>
      {outputs.length > 0 && (
        <div className="dc-chips dp-outputs" role="group" aria-label={t.tower.choose}>
          {outputs.map((item) => {
            const { value, unit } = figure(t, 'rpm', item.rpm ?? 0);
            return (
              <button
                key={item.index}
                type="button"
                className={cx('dc-chip', item === fan && 'is-on')}
                aria-pressed={item === fan}
                onClick={() => void run(pc.place(place, item === fan ? null : item.index))}
              >
                {fanName(t, item)}
                <small>
                  {value} {unit}
                </small>
              </button>
            );
          })}
        </div>
      )}
    </footer>
  );
};

/** Turns the tower while it is held, and finds what is under the pointer the rest of the time. */
const usePointer = (
  scene: React.RefObject<TowerScene>,
  onOver: (target: Target | null) => void,
  onHold: (held: boolean) => void,
  onClick: (target: Target | null) => void,
) => {
  const grip = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const look = useRef(0);
  useEffect(() => () => cancelAnimationFrame(look.current), []);
  const find = ({ nativeEvent: { offsetX, offsetY } }: React.MouseEvent) => scene.current?.at(offsetX, offsetY) ?? null;

  return {
    onPointerDown: (event: React.PointerEvent<HTMLCanvasElement>) => {
      if (event.button !== 0) return;
      event.currentTarget.setPointerCapture(event.pointerId);
      grip.current = { x: event.clientX, y: event.clientY, moved: false };
    },
    onPointerMove: (event: React.PointerEvent<HTMLCanvasElement>) => {
      const from = grip.current;
      if (from) {
        const [x, y] = [event.clientX - from.x, event.clientY - from.y];
        // A hand is never quite still during a click.
        if (!from.moved && Math.hypot(x, y) < 4) return;
        if (!from.moved) {
          onHold(true);
          onOver(null);
        }
        scene.current?.turn(x, y);
        grip.current = { x: event.clientX, y: event.clientY, moved: true };
        return;
      }
      const { offsetX, offsetY } = event.nativeEvent;
      cancelAnimationFrame(look.current);
      look.current = requestAnimationFrame(() => onOver(scene.current?.at(offsetX, offsetY) ?? null));
    },
    onPointerUp: (event: React.PointerEvent<HTMLCanvasElement>) => {
      const from = grip.current;
      grip.current = null;
      onHold(false);
      if (from && !from.moved) onClick(find(event));
    },
    onPointerCancel: () => {
      grip.current = null;
      onHold(false);
    },
    onPointerLeave: () => {
      cancelAnimationFrame(look.current);
      onOver(null);
    },
    onWheel: (event: React.WheelEvent) => scene.current?.zoom(Math.exp(-event.deltaY * 0.0012)),
    onDoubleClick: (event: React.MouseEvent) => find(event) === null && scene.current?.home(),
  };
};
