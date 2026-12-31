// Shown in place of a module until its own window is there, or when it has stopped.
import { Button, BusyCube, TextButton, cx } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import { store, type ModuleEntry } from '../lib/store';
import { texts } from '../lib/texts';
import { isOutdated } from '../lib/updates';
import { Progress } from './Progress';

interface WaitingProps {
  entry: ModuleEntry;
  language: Language;
  onOpen: (route: string) => void;
}

export const Waiting = ({ entry, language, onOpen }: WaitingProps) => {
  const t = texts[language];
  const { title } = entry[language];
  const { step, problem } = entry;

  if (problem && !step) {
    // The program may only work with the Dendro it was made for, so its update goes first.
    const outdated = isOutdated(entry);
    const newer = problem === 'newer';
    const stopped = problem === 'stopped';
    return (
      <div className={cx('hub-wait', !stopped && 'is-late')} role="alert">
        <h1>{stopped ? t.waiting.stopped(title) : t.modules.problem}</h1>
        <p>
          {!stopped
            ? t.problem(problem, title)
            : outdated
              ? t.waiting.outdatedHint
              : t.waiting.stoppedHint}
        </p>
        <div className="hub-actions">
          {newer ? (
            <Button variant="primary" onClick={() => onOpen('updates')}>
              {t.modules.updateDendro}
            </Button>
          ) : (
            outdated && (
              <Button variant="primary" onClick={() => store.install(entry.id)}>
                {t.modules.update}
              </Button>
            )
          )}
          <Button variant={newer || outdated ? 'quiet' : 'primary'} onClick={() => store.restart(entry.id)}>
            {t.restart}
          </Button>
          <TextButton onClick={() => onOpen('modules')}>{t.waiting.back}</TextButton>
        </div>
      </div>
    );
  }
  return (
    <div className="hub-wait is-late" role="status">
      <h1>
        {step === 'remove'
          ? t.waiting.removing(title)
          : step
            ? t.waiting.updating(title)
            : t.waiting.starting(title)}
      </h1>
      <p>
        <BusyCube />
        {step === 'download'
          ? t.steps.download(Math.round(entry.progress * 100))
          : step === 'install'
            ? t.waiting.updatingHint
            : t.waiting.startingHint}
      </p>
      {step === 'download' && <Progress value={entry.progress} label={title} />}
    </div>
  );
};
