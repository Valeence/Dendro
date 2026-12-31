import { useState } from 'react';
import { Segmented, Slider, Toggle } from '@dendro/components/ui';
import type { Sensor } from '../lib/devices';
import type { Texts } from '../lib/texts';
import { DPI, fromScale, nearestDpi, sensorOf, toScale } from '../lib/tune';
import { NumberInput, Row } from './parts';

const USUAL = [400, 800, 1600, 3200];

interface SensitivityProps {
  t: Texts;
  sensor: Sensor;
  /** Every sensitivity the mouse accepts. */
  grid: number[];
  onChange: (sensor: Sensor) => void;
}

export const Sensitivity = ({ t, sensor, grid, onChange }: SensitivityProps) => {
  const [split, setSplit] = useState(sensor.x !== sensor.y);
  const apart = split || sensor.x !== sensor.y;

  const slide = (now: number, place: number) => {
    const next = nearestDpi(grid, fromScale(place, DPI));
    // Where the values are far apart, one step of the slider would fall back on the same one.
    if (next !== now) return next;
    const towards = Math.sign(place - toScale(now, DPI));
    return grid[grid.indexOf(now) + towards] ?? now;
  };
  const axis = (name: 'x' | 'y' | 'both', label: string) => {
    const now = name === 'y' ? sensor.y : sensor.x;
    const set = (dpi: number) => onChange(sensorOf(sensor, dpi, name));
    return (
      <div className="dv-dpi" key={name}>
        <div className="dv-dpi__value">
          <NumberInput label={label} value={now} settle={(typed) => nearestDpi(grid, typed)} onChange={set} />
          <span>{t.dpiUnit}</span>
          {name !== 'both' && <small>{label}</small>}
        </div>
        <Slider
          label={label}
          value={toScale(now, DPI)}
          min={0}
          max={1000}
          step={1}
          onChange={(place) => set(slide(now, place))}
        />
      </div>
    );
  };

  return (
    <>
      <div className="dv-sensitivity">
        {apart ? [axis('x', t.axisX), axis('y', t.axisY)] : axis('both', t.dpi)}
        <div className="dc-chips" role="group" aria-label={t.dpi}>
          {USUAL.map((dpi) => (
            <button
              key={dpi}
              type="button"
              className={sensor.x === dpi && sensor.y === dpi ? 'dc-chip is-on' : 'dc-chip'}
              aria-pressed={sensor.x === dpi && sensor.y === dpi}
              onClick={() => onChange(sensorOf(sensor, dpi, 'both'))}
            >
              {dpi}
            </button>
          ))}
        </div>
      </div>
      <Row title={t.split} hint={t.splitHint}>
        <Toggle
          label={t.split}
          checked={apart}
          onChange={(on) => {
            setSplit(on);
            if (!on) onChange(sensorOf(sensor, sensor.x, 'both'));
          }}
        />
      </Row>
      <Row title={t.lod} hint={t.lodHint}>
        <Segmented
          label={t.lod}
          value={String(sensor.lod)}
          options={t.lods.map((label, index) => ({ value: String(index + 1), label }))}
          onChange={(lod) => onChange({ ...sensor, lod: Number(lod) })}
        />
      </Row>
    </>
  );
};
