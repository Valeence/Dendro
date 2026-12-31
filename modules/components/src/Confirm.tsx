import React from 'react';
import { Button, Dialog, useRetained } from '@dendro/components/ui';
import type { Texts } from './lib/texts';

/** What is about to be done, exactly as it will be sent. */
export interface Question {
  kind: 'install' | 'return';
  drivers: { key: string; name: string; change: string }[];
}

interface ConfirmProps {
  t: Texts;
  question: Question | null;
  origin: () => Element | null;
  onClose: () => void;
  onConfirm: () => void;
}

/** The last word before Windows asks for administrator rights. */
export const Confirm = ({ t, question, origin, onClose, onConfirm }: ConfirmProps) => {
  const shown = useRetained(question);
  const install = shown?.kind === 'install';
  return (
    <Dialog open={question !== null} onClose={onClose} origin={origin} label={t.drivers} className="dk-dialog">
      {shown && (
        <div className="dk-confirm">
          <h2>{install ? (shown.drivers.length > 1 ? t.confirm : t.confirmOne) : t.goBackTitle}</h2>
          <ul>
            {shown.drivers.map((driver) => (
              <li key={driver.key}>
                <strong>{driver.name}</strong>
                <small>{driver.change}</small>
              </li>
            ))}
          </ul>
          <p>{install ? t.confirmHint : t.goBackHint}</p>
          <div className="dk-confirm__actions">
            <Button data-autofocus onClick={onClose}>
              {t.cancel}
            </Button>
            <Button variant="primary" disabled={!question} onClick={onConfirm}>
              {install ? t.install : t.goBackConfirm}
            </Button>
          </div>
        </div>
      )}
    </Dialog>
  );
};
