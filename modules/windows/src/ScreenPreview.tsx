import React, { useRef, useState } from 'react';
import { cx } from '@dendro/components/ui';
import { clamp } from '@dendro/lib/util';
import { LIMITS, type Align, type Rule } from './lib/windows';

interface ScreenPreviewProps {
  rule: Rule;
  width: number;
  height: number;
  onChange: (patch: Partial<Rule>) => void;
}

type Grip = 'move' | 'left' | 'right' | 'top' | 'bottom';

/** The space the drawing of the screen can take, in pixels of the page. */
const SPACE = { width: 700, height: 236 };

/** Sizes follow the pointer by steps, and stick to the edges of the screen. */
const step = (value: number, full: number, minimum: number) => {
  const rounded = Math.round(value / 10) * 10;
  return clamp(Math.abs(rounded - full) < full * 0.015 ? full : rounded, Math.min(minimum, full), full);
};

/**
 * The screen, with the window where the rule puts it. Its sides change its size, and the window
 * itself is dragged to the left, the centre or the right. The fields next to it do the same from the
 * keyboard, so it is hidden from screen readers.
 */
export const ScreenPreview = ({ rule, width, height, onChange }: ScreenPreviewProps) => {
  const ref = useRef<HTMLDivElement | null>(null);
  const [grip, setGrip] = useState<Grip | null>(null);
  const grab = useRef(0);

  const scale = Math.min(SPACE.width / width, SPACE.height / height);
  const shown = { width: Math.min(rule.width, width), height: Math.min(rule.height, height) };
  const spare = width - shown.width;
  const left = rule.align === 'left' ? 0 : rule.align === 'right' ? spare : spare / 2;
  const percent = (value: number, of: number) => `${(value / of) * 100}%`;

  const start = (next: Grip) => (event: React.PointerEvent) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    ref.current?.setPointerCapture(event.pointerId);
    // What was grabbed stays under the pointer.
    const box = ref.current!.getBoundingClientRect();
    grab.current = (event.clientX - box.left) / box.width - (left + shown.width / 2) / width;
    setGrip(next);
  };
  const move = (event: React.PointerEvent) => {
    if (!grip || !ref.current) return;
    const box = ref.current.getBoundingClientRect();
    const x = ((event.clientX - box.left) / box.width) * width;
    const y = ((event.clientY - box.top) / box.height) * height;
    if (grip === 'move') {
      // Compared with the three places the middle of the window can take.
      const middle = x - grab.current * width;
      const places: Array<[Align, number]> = [
        ['left', shown.width / 2],
        ['center', width / 2],
        ['right', width - shown.width / 2],
      ];
      const [align] = places.reduce((best, place) =>
        Math.abs(place[1] - middle) < Math.abs(best[1] - middle) ? place : best,
      );
      if (align !== rule.align && spare > 0) onChange({ align });
    } else if (grip === 'top' || grip === 'bottom') {
      // The window is always centred in height, so both edges move together.
      const next = step(Math.abs(y - height / 2) * 2, height, LIMITS.height[0]);
      if (next !== rule.height) onChange({ height: next });
    } else {
      const wide = {
        left: grip === 'right' ? x : 0,
        center: Math.abs(x - width / 2) * 2,
        right: grip === 'left' ? width - x : 0,
      }[rule.align];
      const next = step(wide, width, LIMITS.width[0]);
      if (next !== rule.width) onChange({ width: next });
    }
  };
  const stop = () => setGrip(null);
  // A side against the edge of the screen stays there.
  const sides: Grip[] = [
    ...(rule.align === 'left' ? [] : ['left' as const]),
    ...(rule.align === 'right' ? [] : ['right' as const]),
    'top',
    'bottom',
  ];

  return (
    <div
      className={cx('dw-screen', grip && 'is-held')}
      ref={ref}
      style={{ width: width * scale, height: height * scale }}
      onPointerMove={move}
      onPointerUp={stop}
      onPointerCancel={stop}
      onLostPointerCapture={stop}
      aria-hidden="true"
    >
      <div
        className={cx('dw-window', rule.borderless && 'is-bare')}
        style={{
          left: percent(left, width),
          top: percent((height - shown.height) / 2, height),
          width: percent(shown.width, width),
          height: percent(shown.height, height),
        }}
        onPointerDown={start('move')}
      >
        <span className="dw-window__bar" />
        <span className="dw-window__size">
          {shown.width} × {shown.height}
        </span>
        {sides.map((side) => (
          <span key={side} className={`dw-grip dw-grip--${side}`} onPointerDown={start(side)} />
        ))}
      </div>
    </div>
  );
};
