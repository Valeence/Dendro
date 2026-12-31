// The panel under the sun of the bar. It dims every screen, whichever module is open.
import React, { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import day from '../brand/day.jpg';
import night from '../brand/night.jpg';
import { hub, type BrightnessState, type Language } from '../lib/hub';
import { OUT, blockBuild, boxOf } from '../lib/motion';
import { clamp, prefersReducedMotion } from '../lib/util';
import { IconClose } from './icons';
import { Toggle } from './ui';

const MIN = 10;
const MAX = 100;
/** The levels of the tray menu. They sit at their place along the slider. */
const LEVELS = [10, 25, 40, 60, 80, 100];

const text = {
  fr: {
    title: 'Luminosité',
    close: 'Fermer',
    dimmed: (part: number) => `Atténuation de ${part} %`,
    clear: 'Sans filtre',
    active: 'Filtre actif',
    resume: 'Reprendre au lancement',
  },
  en: {
    title: 'Brightness',
    close: 'Close',
    dimmed: (part: number) => `Dimmed by ${part}%`,
    clear: 'No filter',
    active: 'Filter on',
    resume: 'Resume at launch',
  },
};

const share = (level: number) => (level - MIN) / (MAX - MIN);

interface BrightnessPanelProps {
  open: boolean;
  onClose: () => void;
  /** The button that opens the panel. */
  anchor: React.RefObject<HTMLElement | null>;
  value: BrightnessState;
  language: Language;
}

export const BrightnessPanel = ({ open, onClose, anchor, value, language }: BrightnessPanelProps) => {
  const t = text[language];
  const id = useId();
  const panel = useRef<HTMLDivElement | null>(null);
  const [mounted, setMounted] = useState(false);
  // The slider follows the hand. Dendro's answer only counts once the hand has stopped.
  const [dragged, setDragged] = useState<number | null>(null);
  const settle = useRef(0);
  const level = dragged ?? value.level;
  const strength = value.on || dragged !== null ? MAX - level : 0;

  const choose = (next: number) => {
    setDragged(next);
    hub.brightness({ level: next, on: true });
    window.clearTimeout(settle.current);
    settle.current = window.setTimeout(() => setDragged(null), 400);
  };
  useEffect(() => () => window.clearTimeout(settle.current), []);

  useLayoutEffect(() => {
    if (open) {
      setMounted(true);
      return undefined;
    }
    if (!panel.current) return undefined;
    return blockBuild(panel.current, {
      from: boxOf(anchor.current),
      reverse: true,
      onDone: () => setMounted(false),
    });
  }, [open, anchor]);

  useLayoutEffect(() => {
    const element = panel.current;
    if (!mounted || !open || !element) return undefined;
    element.querySelector('input')?.focus({ preventScroll: true });
    const stop = blockBuild(element, { from: boxOf(anchor.current) });
    if (!prefersReducedMotion()) {
      element
        .querySelector('.da-light__scene')
        ?.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 420, delay: 120, easing: OUT, fill: 'backwards' });
    }
    return stop;
  }, [mounted, open, anchor]);

  // Closed from inside, the panel gives the focus back to its button.
  const dismiss = useCallback(() => {
    onClose();
    anchor.current?.focus();
  }, [onClose, anchor]);

  useEffect(() => {
    if (!open) return undefined;
    const onPointer = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!panel.current?.contains(target) && !anchor.current?.contains(target)) onClose();
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      dismiss();
    };
    window.addEventListener('pointerdown', onPointer, true);
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('pointerdown', onPointer, true);
      window.removeEventListener('keydown', onKey, true);
    };
  }, [open, onClose, dismiss, anchor]);

  if (!mounted) return null;
  const spaced = (figure: number) => (language === 'fr' ? `${figure} %` : `${figure}%`);
  return (
    <div className="da-light" role="dialog" aria-labelledby={id} ref={panel}>
      <div className="da-light__scene" style={{ '--night': clamp(strength / 60, 0, 1) } as React.CSSProperties}>
        <img src={day} alt="" draggable={false} />
        <img src={night} alt="" draggable={false} />
        <h2 id={id}>{t.title}</h2>
        <button type="button" className="da-light__close" aria-label={t.close} title={t.close} onClick={dismiss}>
          <IconClose size={16} />
        </button>
        <strong>{spaced(MAX - strength)}</strong>
        <p>{strength ? t.dimmed(strength) : t.clear}</p>
      </div>
      <div className="da-light__body">
        <input
          type="range"
          aria-label={t.title}
          aria-valuetext={spaced(level)}
          min={MIN}
          max={MAX}
          value={level}
          style={{ '--share': share(level) } as React.CSSProperties}
          onChange={(event) => choose(Number(event.currentTarget.value))}
        />
        <div className="da-light__levels">
          {LEVELS.map((mark) => (
            <button
              type="button"
              key={mark}
              tabIndex={-1}
              aria-label={spaced(mark)}
              aria-pressed={level === mark}
              style={{ '--share': share(mark) } as React.CSSProperties}
              onClick={() => choose(mark)}
            >
              {mark}
            </button>
          ))}
        </div>
        <div className="da-light__row">
          <p>
            {t.active}
            <small>Ctrl Alt L</small>
          </p>
          <Toggle checked={value.on} label={t.active} onChange={(on) => hub.brightness({ on })} />
        </div>
        <div className="da-light__row">
          <p>{t.resume}</p>
          <Toggle checked={value.resume} label={t.resume} onChange={(resume) => hub.brightness({ resume })} />
        </div>
      </div>
    </div>
  );
};
