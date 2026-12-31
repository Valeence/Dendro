import type { Reading } from './pc';
import type { Texts } from './texts';

export type Measure = 'temperature' | 'load' | 'rpm';

export interface Figure {
  value: string;
  unit: string;
}

export const figure = (t: Texts, measure: Measure, value: number): Figure => ({
  value: t.number(Math.round(value)),
  unit: { temperature: '°C', load: '%', rpm: t.rpm }[measure],
});

export const percent = (t: Texts, value: number) => t.percent(t.number(Math.round(value)));

/** A size the way Windows counts it. */
export const size = (t: Texts, bytes: number) => {
  const gigabytes = bytes / 1024 ** 3;
  if (gigabytes >= 1000) return `${t.number(gigabytes / 1024, 1)} ${t.terabytes}`;
  return `${t.number(gigabytes, gigabytes < 100 ? 1 : 0)} ${t.gigabytes}`;
};

/** What a part is best known by: its temperature, or else how busy it is. */
export const mainMeasure = ({ temperature, load }: Reading): 'temperature' | 'load' | null =>
  temperature !== null ? 'temperature' : load !== null ? 'load' : null;
