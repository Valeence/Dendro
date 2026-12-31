import React, { useEffect, useRef, useState } from 'react';
import { IconChevronDown } from '@dendro/components/icons';
import { BusyCube, Button, Dialog, Segmented, TextButton, Toggle, cx } from '@dendro/components/ui';
import { prefersReducedMotion } from '@dendro/lib/util';
import type { Bank, Memory, MouseReading, Problem } from '../lib/devices';
import { useDraft } from '../lib/draft';
import { NO_SHIFT, feelOf, linkOf, ratesOf, same } from '../lib/tune';
import { ButtonActions } from './ButtonActions';
import { ClickFeel } from './ClickFeel';
import type { Tools } from './Page';
import { Sensitivity } from './Sensitivity';
import { Level, Row, Select } from './parts';

/** Seconds without moving before the mouse rests, then sleeps. */
const STANDBY = [30, 60, 120, 300];
const SLEEP = [120, 300, 600, 1800];

interface MemoryPanelProps extends Tools {
  reading: MouseReading;
  memory: Memory | Problem | null;
  letters: number[];
  onMemory: () => void;
  onActivate: (place: number) => void;
  onProgram: (bank: Bank) => Promise<boolean>;
}

/** The five profiles the mouse keeps itself. */
export const MemoryPanel = (props: MemoryPanelProps) => {
  const { t, reading, memory, onMemory } = props;
  const [place, setPlace] = useState(Math.max(0, reading.profile - 1));
  useEffect(() => {
    if (reading.memory && memory === null) onMemory();
  }, [reading.memory, memory, onMemory]);

  if (!reading.memory || memory === 'memoryUnknown') {
    return (
      <div className="dc-blank">
        <h2>{t.noMemory}</h2>
        <p>{t.noMemoryHint}</p>
      </div>
    );
  }
  if (memory === null) {
    return (
      <div className="dc-blank" role="status">
        <BusyCube />
        <p>{t.reading}</p>
      </div>
    );
  }
  if (typeof memory === 'string') {
    return (
      <div className="dc-blank">
        <p>{t.problems[memory]}</p>
        <Button size="sm" onClick={onMemory}>
          {t.retry}
        </Button>
      </div>
    );
  }
  return (
    <>
      <div className="dv-banks">
        <Segmented
          label={t.bank}
          value={String(place)}
          options={memory.banks.map((_, index) => ({
            value: String(index),
            label: (
              <span className={cx('dv-bank', reading.onboard && reading.profile === index + 1 && 'is-used')}>
                {index + 1}
              </span>
            ),
          }))}
          onChange={(next) => setPlace(Number(next))}
        />
        <p>{reading.onboard && reading.profile === place + 1 ? t.inUse : t.memoryLead}</p>
      </div>
      {memory.banks[place] ? (
        <BankEditor key={place} {...props} memory={memory} bank={memory.banks[place]!} />
      ) : (
        <div className="dc-blank">
          <p>{t.bankUnknown}</p>
        </div>
      )}
    </>
  );
};

type Part = 'stages' | 'clicks' | 'buttons' | 'movement' | 'power';

const BankEditor = (props: MemoryPanelProps & { memory: Memory; bank: Bank }) => {
  const { t, reading, memory, bank, letters, working, blocked, hold } = props;
  const place = bank.number - 1;
  const active = reading.onboard && reading.profile === bank.number;
  const draft = useDraft(bank, hold);
  const wanted = draft.value;
  const change = (patch: Partial<Bank>) => draft.set({ ...wanted, ...patch });
  const [part, setPart] = useState<Part | null>('stages');
  const [asking, setAsking] = useState(false);
  const write = useRef<HTMLButtonElement | null>(null);
  const heads = useRef<Partial<Record<Part, HTMLButtonElement | null>>>({});
  const open = (name: Part) => {
    setPart(part === name ? null : name);
    // The part above closes at the same time, which can take this one out of sight.
    window.setTimeout(
      () =>
        heads.current[name]?.scrollIntoView({
          block: 'nearest',
          behavior: prefersReducedMotion() ? 'auto' : 'smooth',
        }),
      560,
    );
  };
  const stopped = blocked !== null || working !== null;
  // Whether the mouse offers the profile is kept elsewhere in its memory, and written alone.
  const offering = wanted.enabled !== bank.enabled;
  const previous = memory.previous[place];
  const link = linkOf(reading);

  const feel = (index: number) => {
    const name = feelOf(wanted.clicks[index]);
    return name ? t.feels[name] : t.own;
  };
  const summary: Record<Part, string> = {
    stages: `${wanted.stages.flatMap((stage) => (stage ? [stage.x] : [])).join(', ')} ${t.dpiUnit}`,
    clicks: same(wanted.clicks[0], wanted.clicks[1]) ? feel(0) : `${feel(0)}, ${feel(1)}`,
    buttons: '',
    movement: `${wanted.rate[link]} ${t.hz}`,
    power: t.seconds(wanted.sleep),
  };
  const body: Record<Part, () => React.ReactNode> = {
    stages: () => <Stages t={t} bank={wanted} grid={reading.dpi} fallback={reading.tune.sensor} onChange={change} />,
    clicks: () => <ClickFeel t={t} clicks={wanted.clicks} onChange={(clicks) => change({ clicks })} />,
    buttons: () => <ButtonActions t={t} keys={wanted.keys} letters={letters} onChange={(keys) => change({ keys })} />,
    movement: () => (
      <>
        {[1, 0].map((index) => (
          <Row key={index} title={t.rates[index]}>
            <Segmented
              label={t.rates[index]}
              value={String(wanted.rate[index])}
              options={ratesOf(reading, index).map((hz) => ({ value: String(hz), label: hz }))}
              onChange={(hz) => {
                const rate: Bank['rate'] = [...wanted.rate];
                rate[index] = Number(hz);
                change({ rate });
              }}
            />
          </Row>
        ))}
        {wanted.snap <= 1 && (
          <Row title={t.snap} hint={t.snapHint}>
            <Toggle label={t.snap} checked={wanted.snap === 1} onChange={(on) => change({ snap: Number(on) })} />
          </Row>
        )}
        <Row title={t.wheel} hint={t.wheelHint}>
          <Level
            label={t.wheel}
            // Below 100 ms, the mouse only knows « off ».
            value={wanted.wheel >= 10 && wanted.wheel <= 100 ? wanted.wheel : 9}
            min={9}
            max={100}
            text={wanted.wheel >= 10 && wanted.wheel <= 100 ? `${wanted.wheel * 10} ms` : t.off}
            onChange={(wheel) => change({ wheel: wheel < 10 ? 0 : wheel })}
          />
        </Row>
      </>
    ),
    power: () => (
      <>
        <Row title={t.standby} hint={t.standbyHint}>
          <Delay
            t={t}
            label={t.standby}
            value={wanted.standby}
            usual={STANDBY}
            onChange={(standby) => change({ standby })}
          />
        </Row>
        <Row title={t.sleep} hint={t.sleepHint}>
          <Delay t={t} label={t.sleep} value={wanted.sleep} usual={SLEEP} onChange={(sleep) => change({ sleep })} />
        </Row>
      </>
    ),
  };
  const titles: Record<Part, string> = {
    stages: t.stages,
    clicks: t.mouse.clicks,
    buttons: t.buttons,
    movement: t.movement,
    power: t.power,
  };

  return (
    <>
      <div className="dm-scroll dv-scroll">
        {(Object.keys(titles) as Part[]).map((name) => (
          <React.Fragment key={name}>
            <button
              ref={(node) => void (heads.current[name] = node)}
              type="button"
              className={cx('dm-row dv-more', part === name && 'is-open')}
              aria-expanded={part === name}
              onClick={() => open(name)}
            >
              <strong>{titles[name]}</strong>
              <span>{summary[name]}</span>
              <IconChevronDown size={16} />
            </button>
            <div className={cx('dm-fold', part === name && 'is-open')}>
              <div>
                <fieldset className="dv-fields" disabled={stopped || offering}>
                  {body[name]()}
                </fieldset>
              </div>
            </div>
          </React.Fragment>
        ))}
        <Row title={t.offered} hint={active ? t.offeredActive : t.offeredHint}>
          <Toggle
            label={t.offered}
            checked={wanted.enabled}
            disabled={stopped || active || (draft.changed && !offering)}
            onChange={(enabled) => change({ enabled })}
          />
        </Row>
      </div>
      <footer className="dm-foot">
        {draft.changed ? (
          <>
            <Button
              ref={write}
              variant="primary"
              disabled={stopped || wanted.standby >= wanted.sleep}
              busy={working === 'write'}
              onClick={() => setAsking(true)}
            >
              {t.write}
            </Button>
            <Button disabled={working !== null} onClick={draft.reset}>
              {t.cancel}
            </Button>
            <span className="dm-foot__space dv-note">{wanted.standby >= wanted.sleep && t.problems.delays}</span>
          </>
        ) : (
          <>
            {!active && (
              <Button
                variant="primary"
                disabled={stopped || !bank.enabled}
                busy={working === 'use'}
                onClick={() => props.onActivate(place)}
              >
                {t.use}
              </Button>
            )}
            <span className="dm-foot__space" />
            {previous && (
              <TextButton disabled={stopped} onClick={() => draft.set({ ...previous, enabled: bank.enabled })}>
                {t.loadPrevious}
              </TextButton>
            )}
            <TextButton
              disabled={stopped}
              onClick={() =>
                change({
                  stages: bank.stages.map((stage, index) => (index === bank.default ? reading.tune.sensor : stage)),
                  clicks: reading.tune.clicks,
                  rate: reading.tune.rate,
                })
              }
            >
              {t.fromLive}
            </TextButton>
          </>
        )}
      </footer>
      <Dialog
        open={asking}
        onClose={() => setAsking(false)}
        origin={() => write.current}
        label={t.write}
        className="dv-dialog"
      >
        <h2>{t.writeTitle(bank.number)}</h2>
        <p>{t.writeBody}</p>
        <div className="dv-dialog__foot">
          <span />
          <Button size="sm" onClick={() => setAsking(false)}>
            {t.cancel}
          </Button>
          <Button
            size="sm"
            variant="primary"
            data-autofocus
            onClick={() => {
              setAsking(false);
              void props.onProgram(wanted);
            }}
          >
            {t.write}
          </Button>
        </div>
      </Dialog>
    </>
  );
};

interface DelayProps {
  t: Tools['t'];
  label: string;
  value: number;
  usual: number[];
  onChange: (value: number) => void;
}

const Delay = ({ t, label, value, usual, onChange }: DelayProps) => (
  <Select label={label} value={String(value)} onChange={(next) => onChange(Number(next))}>
    {[...new Set([...usual, value])]
      .sort((a, b) => a - b)
      .map((seconds) => (
        <option key={seconds} value={seconds}>
          {t.seconds(seconds)}
        </option>
      ))}
  </Select>
);

interface StagesProps {
  t: Tools['t'];
  bank: Bank;
  grid: number[];
  /** What an empty place starts from. */
  fallback: NonNullable<Bank['stages'][number]>;
  onChange: (patch: Partial<Bank>) => void;
}

/** The five sensitivities the buttons go through. */
const Stages = ({ t, bank, grid, fallback, onChange }: StagesProps) => {
  const [chosen, setChosen] = useState(bank.default);
  const sensor = bank.stages[chosen];
  const set = (stage: Bank['stages'][number]) =>
    onChange({ stages: bank.stages.map((old, index) => (index === chosen ? stage : old)) });
  return (
    <>
      <div className="dv-stages" role="group" aria-label={t.stages}>
        {bank.stages.map((stage, index) => (
          <button
            key={index}
            type="button"
            className={cx('dv-stage', index === chosen && 'is-on')}
            aria-pressed={index === chosen}
            aria-label={t.stage(index + 1)}
            onClick={() => setChosen(index)}
          >
            <strong>{stage ? stage.x : '—'}</strong>
            <small>
              {!stage ? t.empty : index === bank.default ? t.byDefault : index === bank.shift ? t.onShift : t.dpiUnit}
            </small>
          </button>
        ))}
      </div>
      {sensor ? (
        <>
          <Sensitivity key={chosen} t={t} sensor={sensor} grid={grid} onChange={set} />
          <Row title={t.makeDefault} hint={t.makeDefaultHint}>
            <Toggle
              label={t.makeDefault}
              checked={bank.default === chosen}
              // One of them has to be the first: another one takes its place.
              disabled={bank.default === chosen}
              onChange={() => onChange({ default: chosen })}
            />
          </Row>
          <Row title={t.makeShift} hint={t.makeShiftHint}>
            <Toggle
              label={t.makeShift}
              checked={bank.shift === chosen}
              onChange={(on) => onChange({ shift: on ? chosen : NO_SHIFT })}
            />
          </Row>
          {bank.default !== chosen && (
            <div className="dv-pair">
              <TextButton
                onClick={() =>
                  onChange({
                    stages: bank.stages.map((old, index) => (index === chosen ? null : old)),
                    shift: bank.shift === chosen ? NO_SHIFT : bank.shift,
                  })
                }
              >
                {t.removeStage}
              </TextButton>
            </div>
          )}
        </>
      ) : (
        <div className="dv-pair">
          <Button size="sm" onClick={() => set(fallback)}>
            {t.addStage}
          </Button>
        </div>
      )}
    </>
  );
};
