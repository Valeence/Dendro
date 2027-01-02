import React, { useState } from 'react';
import { IconChevronLeft, IconEdit } from '@dendro/components/icons';
import { Button, Segmented, TextButton, cx } from '@dendro/components/ui';
import { CurveEditor } from './CurveEditor';
import { History } from './History';
import { Giant } from './ReadingView';
import { fanName } from './Side';
import {
  PUMP_OUTPUT,
  profile,
  profileNames,
  profileOf,
  sameCurve,
  withKind,
  type Curve,
  type Kind,
  type Source,
} from './lib/curves';
import { figure, percent } from './lib/format';
import { pc, plainName, type Fan, type PcState, type Sample } from './lib/pc';
import type { Texts } from './lib/texts';

/** A fan that follows a curve, or a pump, is never pushed to full speed. */
export const canLocate = ({ control }: PcState, { index, on, curve }: Fan) =>
  !on && index !== PUMP_OUTPUT && curve !== null && curve.kind !== 'pump' && control !== 'conflict';

interface FanViewProps {
  t: Texts;
  state: PcState;
  fan: Fan;
  history: Sample[];
  /** Where it is in the tower, when it is known. */
  place?: string;
  onPlace?: () => void;
  /** Says what went wrong, and whether it worked. */
  run: (action: Promise<void>) => Promise<boolean>;
}

export const FanView = (props: FanViewProps) =>
  props.fan.curve ? <Editor {...props} saved={props.fan.curve} /> : <Watched {...props} />;

/** A fan on a motherboard whose control was never tried: it is only read. */
const Watched = ({ t, state, fan, history }: FanViewProps) => (
  <section className="dm-main">
    <div className="dm-scroll dp-view">
      <header className="dp-head">
        <h2>{fanName(t, fan)}</h2>
      </header>
      <Giant {...figure(t, 'rpm', fan.rpm ?? 0)} />
      <History
        t={t}
        measure="rpm"
        label={t.graph(t.speed)}
        values={history.map((sample) => ({
          time: sample.time,
          value: sample.state.fans.find(({ index }) => index === fan.index)?.rpm ?? null,
        }))}
      />
      <p className="dp-tip">
        {t.readOnly(plainName(state.readings.find(({ part }) => part === 'board')?.name ?? ''))}
      </p>
    </div>
  </section>
);

const Editor = ({ t, state, fan, saved, place, onPlace, run }: FanViewProps & { saved: Curve }) => {
  const [draft, setDraft] = useState<Curve | null>(null);
  const [working, setWorking] = useState<'apply' | 'release' | null>(null);
  const curve = draft ?? saved;
  const live = fan.on && sameCurve(curve, saved);
  const conflict = state.control === 'conflict';
  const chosen = profileOf(curve);
  const followed = state.readings.find(({ part, temperature }) => part === curve.source && temperature !== null);
  const isPump = fan.index === PUMP_OUTPUT;

  const act = async (kind: 'apply' | 'release', action: Promise<void>) => {
    setWorking(kind);
    if ((await run(action)) && kind === 'apply') setDraft(null);
    setWorking(null);
  };
  const status = fan.locating ? t.isLocating : live ? t.isOn : fan.on ? t.isChanged : t.isBoard;

  return (
    <section className="dm-main">
      <div className="dm-scroll dp-view">
        {place && (
          <TextButton className="dp-back" onClick={onPlace}>
            <IconChevronLeft size={14} />
            {place}
          </TextButton>
        )}
        <header className="dp-head">
          <Name key={fan.name} t={t} fan={fan} onRename={(name) => void run(pc.rename(fan.index, name))} />
          <div className="dp-speed">
            <Speed {...figure(t, 'rpm', fan.rpm ?? 0)} />
            {fan.duty !== null && <Speed {...figure(t, 'load', fan.duty)} />}
          </div>
        </header>
        <div className="dp-bar">
          <div className="dc-chips" role="group" aria-label={t.curve}>
            {profileNames.map((name) => (
              <button
                key={name}
                type="button"
                className={cx('dc-chip', chosen === name && 'is-on')}
                aria-pressed={chosen === name}
                disabled={conflict}
                onClick={() => setDraft({ ...curve, points: profile(name, curve) })}
              >
                {t.profiles[name]}
              </button>
            ))}
          </div>
        </div>
        <CurveEditor
          t={t}
          curve={curve}
          temperature={followed?.temperature ?? null}
          live={live}
          disabled={conflict}
          onChange={setDraft}
        />
        {conflict ? (
          <p className="dp-tip">{t.conflict}</p>
        ) : (
          <div className="dp-choices">
            {!isPump && (
              <div className="dc-field">
                <span className="dc-field__label">{t.kind}</span>
                <Segmented<Kind>
                  label={t.kind}
                  value={curve.kind}
                  options={(['fan', 'radiator', 'pump'] as const).map((value) => ({ value, label: t.kinds[value] }))}
                  onChange={(kind) => setDraft(withKind(curve, kind))}
                />
              </div>
            )}
            {curve.kind === 'fan' && (state.graphics || curve.source === 'gpu') && (
              <div className="dc-field">
                <span className="dc-field__label">{t.follows}</span>
                <Segmented<Source>
                  label={t.follows}
                  value={curve.source}
                  options={(['cpu', 'gpu'] as const).map((value) => ({ value, label: t.sources[value] }))}
                  onChange={(source) => setDraft({ ...curve, source })}
                />
              </div>
            )}
          </div>
        )}
      </div>
      <footer className="dm-foot">
        <Button
          variant="primary"
          disabled={conflict || live || working !== null}
          busy={working === 'apply'}
          onClick={() => void act('apply', pc.apply(curve))}
        >
          {t.apply}
        </Button>
        {fan.on && (
          <Button
            disabled={working !== null}
            busy={working === 'release'}
            onClick={() => void act('release', pc.release(fan.index))}
          >
            {t.release}
          </Button>
        )}
        {canLocate(state, fan) && (
          <Button disabled={working !== null} onClick={() => void run(pc.locate(fan.index))}>
            {fan.locating ? t.locating : t.locate}
          </Button>
        )}
        <span className="dm-foot__space dp-status" role="status">
          {!conflict && status}
        </span>
      </footer>
    </section>
  );
};

const Speed = ({ value, unit }: { value: string; unit: string }) => (
  <span className="dp-value">
    {value}
    <small>{unit}</small>
  </span>
);

/** The name, changed in place. */
const Name = ({ t, fan, onRename }: { t: Texts; fan: Fan; onRename: (name: string) => void }) => {
  const [name, setName] = useState(fan.name);
  return (
    <label className="dp-name">
      <input
        type="text"
        aria-label={t.name}
        placeholder={fanName(t, { ...fan, name: '' })}
        maxLength={40}
        spellCheck={false}
        value={name}
        onChange={(event) => setName(event.target.value)}
        onBlur={() => name.trim() !== fan.name && onRename(name)}
        onKeyDown={(event) => {
          if (event.key === 'Enter') event.currentTarget.blur();
        }}
      />
      <IconEdit size={15} />
    </label>
  );
};
