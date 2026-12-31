import React from 'react';
import { IconExternal } from '@dendro/components/icons';
import { Button } from '@dendro/components/ui';
import { PUMP_OUTPUT } from './lib/curves';
import { figure, mainMeasure, type Figure } from './lib/format';
import { plainName, type Fan, type PcState } from './lib/pc';
import type { Texts } from './lib/texts';

export const fanName = (t: Texts, { index, name, curve }: Fan) => {
  if (curve) return name || t.fanName(index, index === PUMP_OUTPUT);
  return t.knownFan(name) || t.fanName(index, false);
};

const delay = (index: number) => ({ '--i': index }) as React.CSSProperties;

interface SideProps {
  t: Texts;
  state: PcState | null;
  chosen: string | number | undefined;
  onChoose: (choice: string | number) => void;
  onConnect: () => void;
  onPawnio: () => void;
}

export const Side = ({ t, state, chosen, onChoose, onConnect, onPawnio }: SideProps) => {
  // A motherboard often says nothing but its name.
  const readings = (state?.readings ?? []).filter((item) => item.part !== 'board' || mainMeasure(item));
  // Nothing is plugged where nothing turns, except where a curve is meant to run.
  const fans = (state?.fans ?? []).filter(({ rpm, on }) => on || (rpm ?? 0) > 0);

  return (
    <aside className="dm-side">
      <h1>{t.title}</h1>
      <nav className="dp-list">
        {!state && <p className="dp-quiet">{t.loading}</p>}
        {readings.map((item, index) => {
          const measure = mainMeasure(item);
          return (
            <button
              key={item.id}
              type="button"
              className="dm-item dp-item"
              style={delay(index)}
              aria-current={chosen === item.id || undefined}
              onClick={() => onChoose(item.id)}
            >
              <span className="dm-item__text">
                <strong>{t.parts[item.part]}</strong>
                {item.name && <small>{plainName(item.name)}</small>}
              </span>
              {measure && <Value {...figure(t, measure, item[measure] ?? 0)} />}
            </button>
          );
        })}
        {state?.helper === 'on' && (
          <>
            <h2 className="dm-group">{t.fans}</h2>
            {fans.length === 0 && <p className="dp-quiet">{t.noFans}</p>}
          </>
        )}
        {fans.map((fan, index) => (
          <button
            key={fan.index}
            type="button"
            className="dm-item dp-item dp-item--fan"
            style={delay(readings.length + index)}
            aria-current={chosen === fan.index || undefined}
            onClick={() => onChoose(fan.index)}
          >
            <span className="dm-item__text">
              <strong>{fanName(t, fan)}</strong>
              {fan.on && <small>{t.curveOn}</small>}
            </span>
            <Value {...figure(t, 'rpm', fan.rpm ?? 0)} />
          </button>
        ))}
      </nav>
      {state && state.helper !== 'on' && <Offer t={t} state={state} onConnect={onConnect} onPawnio={onPawnio} />}
    </aside>
  );
};

const Value = ({ value, unit }: Figure) => (
  <span className="dp-value">
    {value}
    <small>{unit}</small>
  </span>
);

type OfferProps = Pick<SideProps, 't' | 'onConnect' | 'onPawnio'> & { state: PcState };

/** What Windows does not give by itself, and how to get it. */
const Offer = ({ t, state, onConnect, onPawnio }: OfferProps) => {
  if (state.helper === 'missing') return <p className="dp-offer">{t.helper.missing}</p>;
  const starting = state.helper === 'starting';
  if (!state.pawnio && !starting) {
    return (
      <div className="dp-offer">
        <Button icon={<IconExternal size={15} />} onClick={onPawnio}>
          {t.helper.site}
        </Button>
        <p>{t.helper.pawnio}</p>
      </div>
    );
  }
  return (
    <div className="dp-offer">
      <Button variant="primary" busy={starting} onClick={onConnect}>
        {starting ? t.helper.reading : state.waiting ? t.helper.resume : t.helper.read}
      </Button>
      <p>{starting ? t.helper.answer : t.helper.ask}</p>
    </div>
  );
};
