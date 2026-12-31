import { IconExternal } from '@dendro/components/icons';
import { TextButton } from '@dendro/components/ui';
import type { Devices, Found, Profile } from '../lib/devices';
import type { Texts } from '../lib/texts';
import { Battery, Picture, delay } from './parts';

export type Choice = { device: 'mouse' | 'headset' } | { profile: string };

interface SideProps {
  t: Texts;
  devices: Devices;
  /** The devices to show, which can be there without answering. */
  here: Array<'mouse' | 'headset'>;
  profiles: Profile[];
  ioCenter: boolean;
  choice: Choice;
  /** Whether there are settings to save. */
  canSave: boolean;
  onSelect: (choice: Choice) => void;
  onKeyboard: () => void;
  onSave: () => void;
  onImport: () => void;
}

const link = (t: Texts, devices: Devices, kind: 'mouse' | 'headset') => {
  const { reading } = devices[kind] as Found<{ battery: number | null }>;
  if (!reading) return t.noAnswer;
  const words =
    kind === 'mouse'
      ? devices.mouse.reading?.wireless
        ? t.wireless
        : t.wired
      : devices.headset.reading?.docked
        ? t.docked
        : t.undocked;
  return (
    <>
      {words}
      {reading.battery !== null && <Battery percent={reading.battery} t={t} />}
    </>
  );
};

export const Side = (props: SideProps) => {
  const { t, devices, here, profiles, ioCenter, choice, onSelect } = props;
  return (
    <aside className="dm-side">
      <h1>{t.title}</h1>
      <nav className="dv-list">
        <h2 className="dm-group">{t.devices}</h2>
        {here.map((kind, index) => (
          <button
            key={kind}
            type="button"
            className="dm-item"
            style={delay(index)}
            aria-current={('device' in choice && choice.device === kind) || undefined}
            onClick={() => onSelect({ device: kind })}
          >
            <Picture kind={kind} />
            <span className="dm-item__text">
              <strong>{t.names[kind]}</strong>
              <small className="dv-link">{link(t, devices, kind)}</small>
            </span>
          </button>
        ))}
        <h2 className="dm-group">{t.keyboard}</h2>
        <button type="button" className="dm-item dv-keyboard" style={delay(here.length)} onClick={props.onKeyboard}>
          <Picture kind="keyboard" />
          <span className="dm-item__text">
            <strong>{t.names.keyboard}</strong>
            <small>{ioCenter ? t.openIoCenter : t.getIoCenter}</small>
          </span>
          <IconExternal size={15} />
        </button>
        <h2 className="dm-group">{t.profiles}</h2>
        {profiles.map(({ name, mouse, headset }, index) => (
          <button
            key={name}
            type="button"
            className="dm-item"
            style={delay(here.length + 1 + index)}
            aria-current={('profile' in choice && choice.profile === name) || undefined}
            onClick={() => onSelect({ profile: name })}
          >
            <span className="dm-item__text">
              <strong>{name}</strong>
              <small>
                {[mouse && t.names.mouse, headset && t.names.headset].filter(Boolean).join(' · ')}
              </small>
            </span>
          </button>
        ))}
        {profiles.length === 0 && <p className="dv-hint">{t.profilesHint}</p>}
      </nav>
      <div className="dv-side-foot">
        <TextButton disabled={!props.canSave} onClick={props.onSave}>
          {t.saveCurrent}
        </TextButton>
        <TextButton onClick={props.onImport}>{t.import}</TextButton>
      </div>
    </aside>
  );
};
