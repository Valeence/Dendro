import React, { useState } from 'react';
import { Slider, cx } from '@dendro/components/ui';
import type { Texts } from '../lib/texts';
import headset from '../images/headset.webp';
import mouse from '../images/mouse.webp';

export type Kind = 'mouse' | 'headset' | 'keyboard';

export const delay = (index: number) => ({ '--i': index }) as React.CSSProperties;

/** There is no picture of the keyboard: it is drawn, seen from above like the others. */
const Keyboard = () => (
  <svg viewBox="0 0 120 120" fill="none">
    <rect x="8" y="36" width="104" height="48" rx="5" fill="#1c1c1b" stroke="#3b3a37" />
    {[
      [12, 6.4, 12],
      [12, 6.4, 12],
      [11, 7, 12],
      [10, 7.7, 12],
    ].map(([count, width, left], row) =>
      Array.from({ length: count }, (_, key) => (
        <rect
          key={`${row}-${key}`}
          x={left + key * (width + 1.35)}
          y={41 + row * 8}
          width={width}
          height="6.4"
          rx="1.4"
          fill={row === 0 && key === 0 ? '#e0762c' : '#343331'}
        />
      )),
    )}
    {[12, 22, 32, 74, 84, 94].map((x) => (
      <rect key={x} x={x} y="73" width="8.6" height="6.4" rx="1.4" fill="#343331" />
    ))}
    <rect x="42" y="73" width="30.6" height="6.4" rx="1.4" fill="#343331" />
  </svg>
);

export const Picture = ({ kind, size = 'small' }: { kind: Kind; size?: 'small' | 'medium' | 'large' }) => (
  <span className={cx('dv-picture', `dv-picture--${size}`)} aria-hidden="true">
    {kind === 'keyboard' ? <Keyboard /> : <img src={kind === 'mouse' ? mouse : headset} alt="" draggable={false} />}
  </span>
);

export const Battery = ({ percent, t }: { percent: number; t: Texts }) => (
  <span className={cx('dv-battery', percent <= 20 && 'is-low')}>
    <i aria-hidden="true">
      <i style={{ width: `${percent}%` }} />
    </i>
    {t.battery(percent)}
  </span>
);

interface RowProps {
  title: string;
  hint?: string;
  children?: React.ReactNode;
}

export const Row = ({ title, hint, children }: RowProps) => (
  <div className="dm-row">
    <div className="dm-row__text">
      <strong>{title}</strong>
      {hint && <small>{hint}</small>}
    </div>
    {children}
  </div>
);

interface LevelProps {
  label: string;
  value: number;
  min?: number;
  max: number;
  /** The value in words, such as « 7 / 21 ». */
  text: string;
  onChange: (value: number) => void;
}

/** A slider with its value next to it. */
export const Level = ({ label, value, min = 0, max, text, onChange }: LevelProps) => (
  <div className="dv-level">
    <Slider label={label} value={value} min={min} max={max} step={1} onChange={onChange} />
    <output>{text}</output>
  </div>
);

interface NumberProps {
  label: string;
  value: number;
  className?: string;
  /** Gives the value to keep from what was typed. */
  settle: (typed: number) => number;
  onChange: (value: number) => void;
}

/** A number to type. It counts once the field is left, or with Enter. */
export const NumberInput = ({ label, value, className, settle, onChange }: NumberProps) => {
  const [typed, setTyped] = useState<string | null>(null);
  const commit = () => {
    if (typed) onChange(settle(Number(typed)));
    setTyped(null);
  };
  return (
    <input
      className={cx('dv-number', className)}
      type="text"
      inputMode="numeric"
      aria-label={label}
      value={typed ?? String(value)}
      onChange={(event) => setTyped(event.target.value.replace(/\D/g, '').slice(0, 5))}
      onFocus={(event) => event.target.select()}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit();
        if (event.key === 'Escape') setTyped(null);
      }}
    />
  );
};

interface SelectProps {
  label: string;
  value: string;
  disabled?: boolean;
  onChange: (value: string) => void;
  children: React.ReactNode;
}

/** The list of the system, which can be long and goes over the edges of the window. */
export const Select = ({ label, value, disabled, onChange, children }: SelectProps) => (
  <select
    className="dv-select"
    aria-label={label}
    value={value}
    disabled={disabled}
    onChange={(event) => onChange(event.target.value)}
  >
    {children}
  </select>
);
