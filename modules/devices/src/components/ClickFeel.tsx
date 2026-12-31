import { useState } from 'react';
import { Segmented, Toggle, cx } from '@dendro/components/ui';
import type { Click, Clicks } from '../lib/devices';
import type { Texts } from '../lib/texts';
import { FEELS, feelOf, same, type Feel } from '../lib/tune';
import { Level, Row } from './parts';

type Side = 'both' | 'left' | 'right';

/** How the two main buttons answer to the finger. */
export const ClickFeel = ({ t, clicks, onChange }: { t: Texts; clicks: Clicks; onChange: (clicks: Clicks) => void }) => {
  const [side, setSide] = useState<Side>(same(clicks[0], clicks[1]) ? 'both' : 'left');
  const click = clicks[side === 'right' ? 1 : 0];
  const change = (patch: Partial<Click>) =>
    onChange([
      side === 'right' ? clicks[0] : { ...clicks[0], ...patch },
      side === 'left' ? clicks[1] : { ...clicks[1], ...patch },
    ]);
  const feel = feelOf(click);

  return (
    <>
      <div className="dv-pair">
        <Segmented
          label={t.side}
          value={side}
          options={(['both', 'left', 'right'] as const).map((value) => ({ value, label: t.sides[value] }))}
          onChange={(next) => {
            setSide(next);
            // Both show the same values from now on.
            if (next === 'both' && !same(clicks[0], clicks[1])) onChange([click, click]);
          }}
        />
        <div className="dc-chips" role="group" aria-label={t.feel}>
          {(Object.keys(FEELS) as Feel[]).map((name) => (
            <button
              key={name}
              type="button"
              className={cx('dc-chip', feel === name && 'is-on')}
              aria-pressed={feel === name}
              onClick={() => change(FEELS[name])}
            >
              {t.feels[name]}
            </button>
          ))}
        </div>
      </div>
      <Row title={t.point} hint={t.pointHint}>
        <Level
          label={t.point}
          value={click.point}
          min={1}
          max={10}
          text={`${click.point} / 10`}
          onChange={(point) => change({ point })}
        />
      </Row>
      <Row title={t.rapid} hint={t.rapidHint}>
        <Toggle label={t.rapid} checked={click.enabled} onChange={(enabled) => change({ enabled })} />
      </Row>
      <div className={cx('dm-fold', click.enabled && 'is-open')}>
        <div>
          <Row title={t.release} hint={t.releaseHint}>
            <Level
              label={t.release}
              value={click.rapid}
              min={1}
              max={5}
              text={`${click.rapid} / 5`}
              onChange={(rapid) => change({ rapid })}
            />
          </Row>
        </div>
      </div>
      <Row title={t.force} hint={t.forceHint}>
        <Level
          label={t.force}
          value={click.force}
          max={5}
          text={click.force ? `${click.force} / 5` : t.off}
          onChange={(force) => change({ force })}
        />
      </Row>
    </>
  );
};
