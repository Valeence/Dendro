import React from 'react';
import { figure, type Measure } from './lib/format';
import { HISTORY } from './lib/pc';
import type { Texts } from './lib/texts';

const WIDTH = 748;
const HEIGHT = 236;
/** Room for the scale on the right and the times below. */
const RIGHT = 700;
const BOTTOM = 204;
const TOP = 8;

interface HistoryProps {
  t: Texts;
  measure: Measure;
  label: string;
  values: Array<{ time: number; value: number | null }>;
}

/** The scale: round figures around what was read, wide enough for small changes to stay small. */
const scale = (measure: Measure, values: number[]): [number, number] => {
  if (measure === 'load') return [0, 100];
  const step = measure === 'rpm' ? 500 : 10;
  const high = Math.ceil((Math.max(0, ...values) + step / 5) / step) * step;
  if (measure === 'rpm') return [0, high];
  const low = Math.floor((Math.min(...values) - step / 5) / step) * step;
  const spare = Math.max(0, 40 - (high - low));
  return [Math.max(0, low - Math.ceil(spare / 20) * 10), high + Math.floor(spare / 20) * 10];
};

/** The last five minutes. */
export const History = ({ t, measure, label, values }: HistoryProps) => {
  const known = values.filter((item): item is { time: number; value: number } => item.value !== null);
  const [low, high] = scale(measure, known.length ? known.map(({ value }) => value) : [40]);
  const end = values.at(-1)?.time ?? 0;
  const x = (time: number) => RIGHT - ((end - time) / (HISTORY * 1000)) * RIGHT;
  const y = (value: number) => BOTTOM - ((value - low) / (high - low)) * (BOTTOM - TOP);
  const line = known.map(({ time, value }) => `${x(time).toFixed(1)} ${y(value).toFixed(1)}`).join('L');
  const last = known.at(-1);

  return (
    <svg className="dp-history" viewBox={`0 0 ${WIDTH} ${HEIGHT}`} role="img" aria-label={label}>
      <defs>
        <linearGradient id="dp-fade" x1="0" x2="0" y1="0" y2="1">
          <stop offset="0" stopColor="currentColor" stopOpacity="0.16" />
          <stop offset="1" stopColor="currentColor" stopOpacity="0" />
        </linearGradient>
      </defs>
      {[low, (low + high) / 2, high].map((value) => (
        <g key={value}>
          <line className="dp-grid" x1="0" x2={RIGHT} y1={y(value)} y2={y(value)} />
          <text className="dp-tick" x={WIDTH} y={y(value) + 4} textAnchor="end">
            {figure(t, measure, value).value}
          </text>
        </g>
      ))}
      {last && (
        <>
          <g className="dp-drawn">
            <path
              d={`M${x(known[0].time).toFixed(1)} ${BOTTOM}L${line}L${x(last.time).toFixed(1)} ${BOTTOM}Z`}
              fill="url(#dp-fade)"
            />
            <path className="dp-line" d={`M${line}`} />
          </g>
          <circle className="dp-live" cx={x(last.time)} cy={y(last.value)} r="4" />
        </>
      )}
      <text className="dp-tick" x="0" y={HEIGHT - 6}>
        {t.ago}
      </text>
      <text className="dp-tick" x={RIGHT} y={HEIGHT - 6} textAnchor="end">
        {t.now}
      </text>
    </svg>
  );
};
