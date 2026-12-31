import React, { useState } from 'react';
import { Segmented, Slider, cx } from '@dendro/components/ui';
import type { Band, HeadsetTune } from '../lib/devices';
import type { Texts } from '../lib/texts';
import { DB, GAIN, HEAD, HERTZ, MIC, Q, curveOf, shapeOf, shapesOf, slide, toScale } from '../lib/tune';
import { Row } from './parts';

const hertz = (hz: number, t: Texts) => (hz < 1000 ? String(hz) : `${t.number(hz / 1000, hz % 1000 ? 1 : 0)}k`);

interface EqualizerProps {
  t: Texts;
  eq: HeadsetTune['eq'];
  onChange: (eq: HeadsetTune['eq']) => void;
}

/** The ten bands of the headset, or those of its microphone. */
export const Equalizer = ({ t, eq, onChange }: EqualizerProps) => {
  const [side, setSide] = useState(HEAD);
  const [chosen, setChosen] = useState(4);
  const curve = eq[side];
  const setCurve = (next: Band[]) => onChange(side === MIC ? [next, eq[HEAD]] : [eq[MIC], next]);
  const change = (index: number, patch: Partial<Band>) =>
    curve && setCurve(curve.map((band, at) => (at === index ? { ...band, ...patch } : band)));
  const shape = curve && shapeOf(side, curve);
  const band = curve?.[chosen];

  return (
    <>
      <div className="dv-pair">
        <Segmented
          label={t.eqSide}
          value={side === HEAD ? 'head' : 'mic'}
          options={(['head', 'mic'] as const).map((value) => ({ value, label: t.eqSides[value] }))}
          onChange={(next) => setSide(next === 'head' ? HEAD : MIC)}
        />
        {curve && (
          <div className="dc-chips" role="group" aria-label={t.headset.equalizer}>
            {shapesOf(side).map((name) => (
              <button
                key={name}
                type="button"
                className={cx('dc-chip', shape === name && 'is-on')}
                aria-pressed={shape === name}
                onClick={() => setCurve(curveOf(side, name))}
              >
                {t.shapes[name]}
              </button>
            ))}
          </div>
        )}
      </div>
      {!curve && <p className="dv-lead">{t.absent}</p>}
      {curve && (
        <div className="dv-bands">
          {curve.map(({ hz, gain }, index) => (
            <label key={index} className={cx('dv-band', index === chosen && 'is-on')}>
              <output>{t.db(gain / DB)}</output>
              <input
                type="range"
                aria-label={`${t.band(index + 1)}, ${hertz(hz, t)} ${t.hz}`}
                min={-GAIN}
                max={GAIN}
                step={DB / 2}
                value={gain}
                style={{ '--gain': gain / GAIN } as React.CSSProperties}
                onFocus={() => setChosen(index)}
                onPointerDown={() => setChosen(index)}
                onChange={(event) => change(index, { gain: Number(event.target.value) })}
              />
              <small>{hertz(hz, t)}</small>
            </label>
          ))}
        </div>
      )}
      {band && (
        <>
          <Row title={`${t.band(chosen + 1)} · ${t.frequency}`}>
            <div className="dv-level">
              <Slider
                label={t.frequency}
                value={toScale(band.hz, HERTZ)}
                min={0}
                max={1000}
                // With larger steps, the slider would round the place and change the value by itself.
                step={1}
                onChange={(place) => change(chosen, { hz: slide(band.hz, place, HERTZ) })}
              />
              <output>
                {band.hz} {t.hz}
              </output>
            </div>
          </Row>
          <Row title={`${t.band(chosen + 1)} · ${t.width}`} hint={t.widthHint}>
            <div className="dv-level">
              <Slider
                label={t.width}
                value={toScale(band.q, Q)}
                min={0}
                max={1000}
                step={1}
                onChange={(place) => change(chosen, { q: slide(band.q, place, Q) })}
              />
              <output>{t.number(band.q / 32, 2)}</output>
            </div>
          </Row>
        </>
      )}
    </>
  );
};
