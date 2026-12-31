import React, { useState } from 'react';
import { Segmented } from '@dendro/components/ui';
import { History } from './History';
import { figure, mainMeasure, percent, size } from './lib/format';
import { plainName, type Reading, type Sample } from './lib/pc';
import type { Texts } from './lib/texts';

interface ReadingViewProps {
  t: Texts;
  reading: Reading;
  history: Sample[];
}

export const ReadingView = ({ t, reading, history }: ReadingViewProps) => {
  const [wanted, setWanted] = useState<'temperature' | 'load'>('temperature');
  // How full a drive is does not change in five minutes.
  const isDrive = reading.part === 'drive';
  const both = reading.temperature !== null && reading.load !== null && !isDrive;
  const measure = both ? wanted : mainMeasure(reading);
  const title = plainName(reading.name);

  return (
    <section className="dm-main">
      <div className="dm-scroll dp-view">
        <header className="dp-head">
          <div>
            <h2>{t.parts[reading.part]}</h2>
            {title && <p>{title}</p>}
          </div>
          {both && (
            <Segmented
              label={t.graph(t.parts[reading.part])}
              value={wanted}
              options={[
                { value: 'temperature', label: t.temperature },
                { value: 'load', label: t.load },
              ]}
              onChange={setWanted}
            />
          )}
        </header>
        {measure ? (
          <>
            <Giant {...figure(t, measure, reading[measure] ?? 0)} />
            {isDrive && measure === 'load' ? (
              <div className="dp-space" style={{ '--share': (reading.load ?? 0) / 100 } as React.CSSProperties} />
            ) : (
              <History
                t={t}
                measure={measure}
                label={t.graph(t[measure])}
                values={history.map(({ time, state }) => ({
                  time,
                  value: state.readings.find(({ id }) => id === reading.id)?.[measure] ?? null,
                }))}
              />
            )}
          </>
        ) : (
          <p className="dp-quiet dp-none">{t.nothing}</p>
        )}
        <Stats items={stats(t, reading, measure)} />
      </div>
    </section>
  );
};

export const Giant = ({ value, unit }: { value: string; unit: string }) => (
  <p className="dp-giant">
    {value}
    <small>{unit}</small>
  </p>
);

type Stat = [label: string, value: string];

const stats = (t: Texts, reading: Reading, shown: 'temperature' | 'load' | null): Stat[] => {
  const { temperature, load, watts, mhz, rpm, used, total } = reading;
  const items: Array<Stat | false> = [
    shown === 'load' && temperature !== null && [t.temperature, `${t.number(Math.round(temperature))} °C`],
    shown === 'temperature' && load !== null && [reading.part === 'drive' ? t.filled : t.load, percent(t, load)],
    watts !== null && [t.power, `${t.number(Math.round(watts))} W`],
    mhz !== null && [t.clock, `${t.number(mhz / 1000, 1)} GHz`],
    rpm !== null && [t.fan, `${t.number(Math.round(rpm))} ${t.rpm}`],
    used !== null && reading.part === 'memory' && [t.used, size(t, used)],
    used !== null && total !== null && [t.free, size(t, total - used)],
    total !== null && [t.size, size(t, total)],
  ];
  return items.filter((item): item is Stat => item !== false);
};

const Stats = ({ items }: { items: Stat[] }) => (
  <dl className="dp-stats">
    {items.map(([label, value]) => (
      <div key={label}>
        <dt>{label}</dt>
        <dd>{value}</dd>
      </div>
    ))}
  </dl>
);
