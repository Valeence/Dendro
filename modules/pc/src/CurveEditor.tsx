import React, { useRef, useState } from 'react';
import { cx } from '@dendro/components/ui';
import { DEGREES, floorOf, move, speedAt, type Curve } from './lib/curves';
import { percent } from './lib/format';
import type { Texts } from './lib/texts';

const WIDTH = 748;
const HEIGHT = 340;
const LEFT = 48;
const TOP = 14;
const BOTTOM = 306;
/** The temperatures at both ends. */
const [COLD, HOT] = [25, 95];

interface CurveEditorProps {
  t: Texts;
  curve: Curve;
  /** What the curve follows, now. */
  temperature: number | null;
  /** Whether the fan really follows it. */
  live: boolean;
  disabled: boolean;
  onChange: (curve: Curve) => void;
}

export const CurveEditor = ({ t, curve, temperature, live, disabled, onChange }: CurveEditorProps) => {
  const svg = useRef<SVGSVGElement | null>(null);
  const [held, setHeld] = useState<number | null>(null);
  const floor = floorOf(curve);
  // A little of what is below the minimum stays in sight, so the limit is understood.
  const bottom = floor - (100 - floor) / 3;
  const x = (degrees: number) => LEFT + ((Math.min(HOT, Math.max(COLD, degrees)) - COLD) / (HOT - COLD)) * (WIDTH - LEFT);
  const y = (speed: number) => BOTTOM - ((speed - bottom) / (100 - bottom)) * (BOTTOM - TOP);

  const drag = (event: React.PointerEvent) => {
    const box = svg.current?.getBoundingClientRect();
    if (held === null || !box) return;
    const at = ((event.clientY - box.top) * HEIGHT) / box.height;
    onChange(move(curve, held, bottom + ((BOTTOM - at) / (BOTTOM - TOP)) * (100 - bottom)));
  };
  const onKey = (event: React.KeyboardEvent, index: number) => {
    const speed = curve.points[index];
    const next = { ArrowUp: speed + 1, ArrowRight: speed + 1, ArrowDown: speed - 1, ArrowLeft: speed - 1 }[event.key];
    const far = { PageUp: speed + 10, PageDown: speed - 10, Home: floor, End: 100 }[event.key];
    const value = next ?? far;
    if (value === undefined) return;
    event.preventDefault();
    onChange(move(curve, index, value));
  };

  const points = curve.points.map((speed, index) => `${x(DEGREES[index]).toFixed(1)} ${y(speed).toFixed(1)}`);
  const path = `M${LEFT} ${y(curve.points[0]).toFixed(1)}L${points.join('L')}L${WIDTH} ${y(100).toFixed(1)}`;

  return (
    <svg
      ref={svg}
      className={cx('dp-curve', live && 'is-live', held !== null && 'is-held', disabled && 'is-off')}
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      role="group"
      aria-label={t.curve}
      onPointerMove={drag}
      onPointerUp={() => setHeld(null)}
      onPointerCancel={() => setHeld(null)}
    >
      {[floor, (floor + 100) / 2, 100].map((speed) => (
        <g key={speed}>
          <line className="dp-grid" x1={LEFT} x2={WIDTH} y1={y(speed)} y2={y(speed)} />
          <text className="dp-tick" x="0" y={y(speed) + 4}>
            {percent(t, speed)}
          </text>
        </g>
      ))}
      <rect className="dp-below" x={LEFT} y={y(floor)} width={WIDTH - LEFT} height={BOTTOM - y(floor)} />
      <text className="dp-tick" x={LEFT + 10} y={y(floor) + 20}>
        {t.minimum}
      </text>
      {DEGREES.map((degrees) => (
        <text key={degrees} className="dp-tick" x={x(degrees)} y={HEIGHT - 8} textAnchor="middle">
          {degrees} °C
        </text>
      ))}
      {temperature !== null && (
        <g className="dp-now" style={{ transform: `translateX(${x(temperature)}px)` }}>
          <line y1={TOP} y2={BOTTOM} />
          <text x="8" y={BOTTOM - 8}>
            {Math.round(temperature)} °C
          </text>
        </g>
      )}
      <path className="dp-line" d={path} style={{ d: `path("${path}")` } as React.CSSProperties} />
      {curve.points.map((speed, index) => {
        const last = index === DEGREES.length - 1;
        return (
          <g
            key={DEGREES[index]}
            className={cx('dp-point', last && 'is-fixed', held === index && 'is-held')}
            style={{ transform: `translate(${x(DEGREES[index])}px, ${y(speed)}px)` }}
            {...(!last &&
              !disabled && {
                role: 'slider',
                tabIndex: 0,
                'aria-orientation': 'vertical',
                'aria-label': `${DEGREES[index]} °C`,
                'aria-valuemin': floor,
                'aria-valuemax': 100,
                'aria-valuenow': speed,
                'aria-valuetext': t.point(percent(t, speed), DEGREES[index]),
                onKeyDown: (event: React.KeyboardEvent) => onKey(event, index),
                onPointerDown: (event: React.PointerEvent) => {
                  if (event.button !== 0) return;
                  svg.current?.setPointerCapture(event.pointerId);
                  setHeld(index);
                },
              })}
          >
            <circle className="dp-point__area" r="24" />
            <circle className="dp-point__dot" r={last ? 4 : 7} />
            {!last && (
              <text x="8" y="-15" textAnchor="end">
                {percent(t, speed)}
              </text>
            )}
          </g>
        );
      })}
      {temperature !== null && (
        <circle className="dp-live" cx={x(temperature)} cy={y(speedAt(curve.points, temperature))} r="4" />
      )}
    </svg>
  );
};
