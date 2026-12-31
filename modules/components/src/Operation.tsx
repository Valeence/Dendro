import React from 'react';
import { IconCheck } from '@dendro/components/icons';
import { BusyCube, cx } from '@dendro/components/ui';
import type { State, Step } from './lib/components';
import type { Texts } from './lib/texts';

const STEPS: Step[] = ['permission', 'checking', 'backup', 'download', 'install'];

interface OperationProps {
  t: Texts;
  returning: boolean;
  progress: State['progress'];
}

/** What Windows is doing with administrator rights, one step after the other. */
export const Operation = ({ t, returning, progress }: OperationProps) => {
  const steps = STEPS.filter((step) => !returning || step !== 'download');
  const now = progress ? steps.indexOf(progress.step) : 0;
  return (
    <div className="dk-operation">
      <h2>{returning ? t.returningTitle : t.installingTitle}</h2>
      <p>{t.installingHint}</p>
      <ol>
        {steps.map((step, index) => (
          <li
            key={step}
            className={cx(index < now && 'is-done', index === now && 'is-now')}
            aria-current={index === now ? 'step' : undefined}
          >
            <span className="dk-operation__mark">
              {index < now ? <IconCheck size={14} /> : index === now ? <BusyCube /> : null}
            </span>
            {t.steps[step]}
            {index === now && progress && progress.of > 1 && <small>{t.position(progress.at, progress.of)}</small>}
          </li>
        ))}
      </ol>
    </div>
  );
};
