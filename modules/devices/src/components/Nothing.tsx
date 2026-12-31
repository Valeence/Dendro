import { IconArrowUpRight } from '@dendro/components/icons';
import { TextButton } from '@dendro/components/ui';
import type { Problem } from '../lib/devices';
import type { Texts } from '../lib/texts';
import { Picture, delay, type Kind } from './parts';

interface NothingProps {
  t: Texts;
  /** What the mouse that is there said, if any. */
  problem: Problem | null;
  ioCenter: boolean;
  onKeyboard: () => void;
}

/** What most people see: which devices can be set up here. */
export const Nothing = ({ t, problem, ioCenter, onKeyboard }: NothingProps) => (
  <div className="dc-view dm-page dv-nothing">
    <h1>{t.none}</h1>
    <p className="dm-lead">
      {problem === 'otherModel' ? t.noneOther : problem === 'asleep' ? t.noneAsleep : t.noneLead}
    </p>
    <ul className="dv-models">
      {(['mouse', 'headset', 'keyboard'] as Kind[]).map((kind, index) => (
        <li key={kind} style={delay(index)}>
          <Picture kind={kind} size="large" />
          <small>{t.makers[kind]}</small>
          <strong>{t.names[kind]}</strong>
          <p>{t.can[kind]}</p>
          {kind === 'keyboard' && (
            <TextButton onClick={onKeyboard}>
              {ioCenter ? t.openIoCenter : t.getIoCenter}
              <IconArrowUpRight size={13} />
            </TextButton>
          )}
        </li>
      ))}
    </ul>
  </div>
);
