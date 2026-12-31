import React, { useRef, useState } from 'react';
import { Button, Dialog, Field, TextButton, useRetained } from '@dendro/components/ui';
import type { HeadsetTune, MouseTune, Profile } from '../lib/devices';
import type { Texts } from '../lib/texts';
import { HEAD, feelOf, same, shapeOf } from '../lib/tune';
import { Blocked, type Tools } from './Page';
import { Picture, type Kind } from './parts';

interface ProfilePageProps extends Tools {
  profile: Profile;
  /** The devices that can receive the profile now. */
  here: Record<'mouse' | 'headset', boolean>;
  onRename: (name: string) => Promise<boolean>;
  onApply: () => void;
  onUpdate: () => void;
  onExport: () => void;
  onRemove: () => void;
}

const mouseWords = (t: Texts, { sensor, clicks, rate }: MouseTune) => {
  const feel = same(clicks[0], clicks[1]) ? feelOf(clicks[0]) : undefined;
  const dpi = sensor.x === sensor.y ? sensor.x : `${sensor.x} × ${sensor.y}`;
  return [`${dpi} ${t.dpiUnit}`, `${rate[1]} ${t.hz}`, t.clicksSummary(feel ? t.feels[feel] : t.own)];
};

const headsetWords = (t: Texts, { eq, gate, side }: HeadsetTune): string[] => {
  const curve = eq[HEAD];
  const shape = curve && shapeOf(HEAD, curve);
  return [
    curve && t.eqSummary(shape ? t.shapes[shape] : t.own),
    gate !== null && t.gateSummary(t.gates[gate]),
    side !== null && t.sidetoneSummary(side),
  ].filter((words) => typeof words === 'string');
};

export const ProfilePage = (props: ProfilePageProps) => {
  const { t, profile, here, working, blocked, onRename } = props;
  const [name, setName] = useState(profile.name);
  /** What waits for a yes, because the settings of the profile would be lost. */
  const [asked, setAsked] = useState<'update' | 'remove' | null>(null);
  const shown = useRetained(asked);
  const origin = useRef<HTMLButtonElement | null>(null);
  const ask = (what: 'update' | 'remove') => (event: React.MouseEvent<HTMLButtonElement>) => {
    origin.current = event.currentTarget;
    setAsked(what);
  };
  const rename = async () => {
    if (name.trim() === profile.name || !(await onRename(name))) setName(profile.name);
  };
  const parts: Array<{ kind: Kind & keyof typeof here; words: string[] | null; none: string }> = [
    { kind: 'mouse', words: profile.mouse && mouseWords(t, profile.mouse), none: t.noMouse },
    { kind: 'headset', words: profile.headset && headsetWords(t, profile.headset), none: t.noHeadset },
  ];
  const useful = parts.some(({ kind, words }) => words && here[kind]);

  return (
    <section className="dm-main">
      <Blocked t={t} why={blocked} />
      <div className="dm-scroll dv-profile">
        <Field
          label={t.name}
          value={name}
          maxLength={42}
          onChange={(event) => setName(event.target.value)}
          onBlur={() => void rename()}
          onKeyDown={(event) => {
            if (event.key === 'Enter') event.currentTarget.blur();
          }}
        />
        <h2>{t.contains}</h2>
        <div>
          {parts.map(({ kind, words, none }) => (
            <div key={kind} className={words ? 'dm-row dv-part' : 'dm-row dv-part is-empty'}>
              <Picture kind={kind} size="medium" />
              <div className="dm-row__text">
                <strong>{t.names[kind]}</strong>
                <small>{words ? words.join(' · ') : none}</small>
                {words && !here[kind] && <small className="dv-away">{t.away}</small>}
              </div>
            </div>
          ))}
        </div>
        {profile.headset && <p className="dv-lead">{t.volumeKept}</p>}
      </div>
      <footer className="dm-foot">
        <Button
          variant="primary"
          disabled={!useful || blocked !== null || working !== null}
          busy={working === 'profile'}
          onClick={props.onApply}
        >
          {t.apply}
        </Button>
        <Button disabled={working !== null} onClick={props.onExport}>
          {t.export}
        </Button>
        <span className="dm-foot__space" />
        {(here.mouse || here.headset) && (
          <TextButton disabled={working !== null} onClick={ask('update')}>
            {t.update}
          </TextButton>
        )}
        <TextButton disabled={working !== null} onClick={ask('remove')}>
          {t.remove}
        </TextButton>
      </footer>
      <Dialog
        open={asked !== null}
        onClose={() => setAsked(null)}
        origin={() => origin.current}
        label={profile.name}
        className="dv-dialog"
      >
        {shown && (
          <>
            <h2>{t.asked[shown]}</h2>
            <p>{t.askedHint[shown]}</p>
            <div className="dv-dialog__foot">
              <span />
              <Button size="sm" onClick={() => setAsked(null)}>
                {t.cancel}
              </Button>
              <Button
                size="sm"
                variant="primary"
                data-autofocus
                onClick={() => {
                  setAsked(null);
                  if (shown === 'update') props.onUpdate();
                  else props.onRemove();
                }}
              >
                {shown === 'update' ? t.replace : t.remove}
              </Button>
            </div>
          </>
        )}
      </Dialog>
    </section>
  );
};
