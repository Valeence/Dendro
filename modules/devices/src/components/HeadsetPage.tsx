import { useState } from 'react';
import { IconMute, IconVolume } from '@dendro/components/icons';
import { IconButton, Segmented } from '@dendro/components/ui';
import type { HeadsetReading, HeadsetTune, Levels } from '../lib/devices';
import { useDraft } from '../lib/draft';
import type { Texts } from '../lib/texts';
import { Equalizer } from './Equalizer';
import { Blocked, Foot, Head, type Tools } from './Page';
import { Battery, Level, Row } from './parts';

export interface HeadsetValues {
  tune: HeadsetTune;
  levels: Levels;
}

interface HeadsetPageProps extends Tools {
  reading: HeadsetReading;
  levels: Levels;
  undo: boolean;
  onApply: (wanted: HeadsetValues) => void;
  onUndo: () => void;
}

export const HeadsetPage = (props: HeadsetPageProps) => {
  const { t, reading, levels, working, blocked, hold } = props;
  const [section, setSection] = useState<keyof typeof t.headset>('sound');
  const draft = useDraft<HeadsetValues>({ tune: reading.tune, levels }, hold);
  const { tune } = draft.value;
  const change = (patch: Partial<HeadsetTune>) => draft.set({ ...draft.value, tune: { ...tune, ...patch } });

  return (
    <section className="dm-main">
      <Head
        t={t}
        kind="headset"
        detail={
          <>
            {reading.docked ? t.docked : t.undocked}
            {reading.battery !== null && <Battery percent={reading.battery} t={t} />}
          </>
        }
        section={section}
        sections={t.headset}
        onSection={setSection}
      />
      <Blocked t={t} why={blocked} />
      <div className="dm-scroll dv-scroll" key={section}>
        <fieldset className="dv-fields" disabled={blocked !== null || working !== null}>
          {section === 'sound' && (
            <Sound
              t={t}
              tune={tune}
              mix={reading.mix}
              levels={draft.value.levels}
              onChange={change}
              onLevels={(next) => draft.set({ ...draft.value, levels: next })}
            />
          )}
          {section === 'equalizer' && <Equalizer t={t} eq={tune.eq} onChange={(eq) => change({ eq })} />}
          {section === 'stream' && <Stream t={t} mixer={tune.mixer} onChange={(mixer) => change({ mixer })} />}
        </fieldset>
      </div>
      <Foot {...props} changed={draft.changed} onApply={() => props.onApply(draft.value)} onCancel={draft.reset} />
    </section>
  );
};

interface VolumeProps {
  t: Texts;
  name: string;
  level: number;
  max: number;
  muted: boolean;
  text: string;
  onChange: (level: number, muted: boolean) => void;
}

/** A volume that can be cut. */
const Volume = ({ t, name, level, max, muted, text, onChange }: VolumeProps) => (
  <div className="dv-volume">
    <Level
      label={name}
      value={level}
      max={max}
      text={muted ? t.silent : text}
      onChange={(next) => onChange(next, muted)}
    />
    <IconButton label={muted ? t.muteOff(name) : t.muteOn(name)} active={muted} onClick={() => onChange(level, !muted)}>
      {muted ? <IconMute size={16} /> : <IconVolume size={16} />}
    </IconButton>
  </div>
);

interface SoundProps {
  t: Texts;
  tune: HeadsetTune;
  mix: number | null;
  levels: Levels;
  onChange: (patch: Partial<HeadsetTune>) => void;
  onLevels: (levels: Levels) => void;
}

const Sound = ({ t, tune, mix, levels, onChange, onLevels }: SoundProps) => (
  <>
    {tune.volume !== null && (
      <Row title={t.volume} hint={t.volumeHint}>
        <Level
          label={t.volume}
          value={tune.volume}
          max={21}
          text={`${tune.volume} / 21`}
          onChange={(volume) => onChange({ volume })}
        />
      </Row>
    )}
    {tune.side !== null && (
      <Row title={t.sidetone} hint={t.sidetoneHint}>
        <Level
          label={t.sidetone}
          value={tune.side}
          max={6}
          text={tune.side ? `${tune.side} / 6` : t.off}
          onChange={(side) => onChange({ side })}
        />
      </Row>
    )}
    {tune.gate !== null && (
      <Row title={t.gate} hint={t.gateHint}>
        <Segmented
          label={t.gate}
          value={String(tune.gate)}
          options={Object.entries(t.gates).map(([value, label]) => ({ value, label }))}
          onChange={(gate) => onChange({ gate: Number(gate) })}
        />
      </Row>
    )}
    {tune.light !== null && (
      <Row title={t.light}>
        <Level
          label={t.light}
          value={tune.light}
          max={100}
          text={t.battery(tune.light)}
          onChange={(light) => onChange({ light })}
        />
      </Row>
    )}
    {mix !== null && (
      <Row title={t.mix} hint={t.mixHint}>
        <span className="dv-mix">
          <i aria-hidden="true">
            <i style={{ left: `${(mix / 12) * 100}%` }} />
          </i>
          {mix === 6 ? t.mixEven : mix < 6 ? t.mixGame : t.mixVoice}
        </span>
      </Row>
    )}
    {levels.some(Boolean) && <h2 className="dv-group">{t.windows}</h2>}
    {levels.map(
      (value, index) =>
        value && (
          <Row key={index} title={t.levels[index]}>
            <Volume
              t={t}
              name={t.levels[index]}
              level={value.level}
              max={100}
              muted={value.muted}
              text={t.battery(value.level)}
              onChange={(level, muted) => onLevels(levels.map((old, at) => (at === index ? { level, muted } : old)))}
            />
          </Row>
        ),
    )}
  </>
);

interface StreamProps {
  t: Texts;
  mixer: HeadsetTune['mixer'];
  onChange: (mixer: HeadsetTune['mixer']) => void;
}

/** What the stream port of the base carries. */
const Stream = ({ t, mixer, onChange }: StreamProps) =>
  mixer ? (
    <>
      <p className="dv-lead">{t.streamLead}</p>
      {mixer.map(({ level, mute }, index) => (
        <Row key={index} title={t.channels[index]}>
          <Volume
            t={t}
            name={t.channels[index]}
            level={level}
            max={32}
            muted={mute}
            text={`${level} / 32`}
            onChange={(next, muted) =>
              onChange(mixer.map((old, at) => (at === index ? { level: next, mute: muted } : old)))
            }
          />
        </Row>
      ))}
    </>
  ) : (
    <p className="dv-lead">{t.absent}</p>
  );
