import React from 'react';
import { Button, Segmented, TextButton } from '@dendro/components/ui';
import { IconWarning } from '@dendro/components/icons';
import type { Devices } from '../lib/devices';
import type { Texts } from '../lib/texts';
import { Picture, type Kind } from './parts';

/** What is being done, to show it on its button. */
export type Work = 'apply' | 'back' | 'write' | 'use' | 'profile';

/** What the page of a device needs from the rest. */
export interface Tools {
  t: Texts;
  working: Work | null;
  blocked: Devices['blocked'];
  hold: (on: boolean) => void;
}

interface HeadProps<T extends string> {
  t: Texts;
  kind: Kind;
  detail: React.ReactNode;
  section?: T;
  sections?: Record<T, string>;
  onSection?: (section: T) => void;
}

export const Head = <T extends string>({ t, kind, detail, section, sections, onSection }: HeadProps<T>) => (
  <header className="dv-head">
    <Picture kind={kind} size="medium" />
    <div className="dv-head__text">
      <h2>{t.names[kind]}</h2>
      <p>{detail}</p>
    </div>
    {section && sections && onSection && (
      <Segmented
        label={t.sections}
        value={section}
        options={(Object.keys(sections) as T[]).map((value) => ({ value, label: sections[value] }))}
        onChange={onSection}
      />
    )}
  </header>
);

/** Says why nothing can be changed for now. */
export const Blocked = ({ t, why }: { t: Texts; why: Devices['blocked'] }) =>
  why && (
    <div className="dv-notice" role="status">
      <IconWarning size={18} />
      <div>
        <strong>{t.blocked[why]}</strong>
        <p>{t.blockedHint[why]}</p>
      </div>
    </div>
  );

interface FootProps extends Tools {
  changed: boolean;
  /** Whether there are settings from before to go back to. */
  undo: boolean;
  note?: string;
  onApply: () => void;
  onCancel: () => void;
  onUndo: () => void;
}

export const Foot = ({ t, working, blocked, changed, undo, note, onApply, onCancel, onUndo }: FootProps) => {
  const stopped = blocked !== null || working !== null;
  return (
    <footer className="dm-foot">
      <Button variant="primary" disabled={!changed || stopped} busy={working === 'apply'} onClick={onApply}>
        {t.apply}
      </Button>
      {changed && (
        <Button disabled={working !== null} onClick={onCancel}>
          {t.cancel}
        </Button>
      )}
      <span className="dm-foot__space dv-note">{note}</span>
      {undo && !changed && (
        <TextButton disabled={stopped} onClick={onUndo}>
          {t.back}
        </TextButton>
      )}
    </footer>
  );
};
