// The versions of Dendro and of its modules, brought up to date together.
import React from 'react';
import { IconRetry } from '@dendro/components/icons';
import { BusyCube, Button, cx } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import { moment } from '../lib/format';
import { store, type Problem, type Store } from '../lib/store';
import { texts } from '../lib/texts';
import { isOutdated, type useUpdateAll } from '../lib/updates';
import { Progress } from './Progress';

interface UpdatesProps {
  state: Store;
  language: Language;
  all: ReturnType<typeof useUpdateAll>;
}

export const Updates = ({ state, language, all }: UpdatesProps) => {
  const t = texts[language];
  const own = state.modules.filter((entry) => entry.installed);
  const outdated = own.filter(isOutdated).length;
  const count = outdated + (state.latest ? 1 : 0);
  const time = state.checked === null ? null : moment(state.checked, language);

  const title = count > 0 ? t.updates.some(count) : time ? t.updates.none : t.updates.title;
  const lead =
    count === 0
      ? time
        ? t.updates.current
        : t.updates.unknown
      : !state.latest
        ? t.updates.modulesOnly
        : outdated > 0
          ? t.updates.both
          : t.updates.dendroOnly;
  return (
    <>
      <header className="hub-head">
        <h1>{title}</h1>
        {state.problem ? <p className="hub-problem">{t.problem(state.problem)}</p> : <p>{lead}</p>}
      </header>
      <ul className="hub-list">
        <Version
          index={0}
          title="Dendro"
          tag={t.updates.dendro}
          installed={state.version}
          latest={state.latest}
          known={time !== null}
          progress={state.updating}
          step={
            state.updating === null
              ? null
              : state.updating < 1
                ? t.steps.download(Math.round(state.updating * 100))
                : t.steps.install
          }
          language={language}
        />
        {own.map((entry, index) => (
          <Version
            key={entry.id}
            index={index + 1}
            title={entry[language].title}
            tag={entry[language].tag}
            installed={entry.installed!}
            latest={isOutdated(entry) ? entry.latest : null}
            known={time !== null}
            progress={entry.step === 'download' ? entry.progress : null}
            step={
              entry.step === 'download'
                ? t.steps.download(Math.round(entry.progress * 100))
                : entry.step && t.steps[entry.step]
            }
            problem={entry.problem}
            language={language}
          />
        ))}
      </ul>
      <footer className="hub-foot">
        <p className="hub-last">
          <small>{t.updates.last}</small>
          {time ? (
            <span>
              <strong>{time.hour}</strong> {time.day}
            </span>
          ) : (
            <strong>{t.updates.never}</strong>
          )}
        </p>
        <Button icon={<IconRetry size={15} />} busy={state.checking} disabled={all.running} onClick={store.check}>
          {t.updates.check}
        </Button>
        {count > 0 && (
          <Button key={count} variant="primary" disabled={all.running || state.checking} onClick={all.start}>
            {count === 1 ? t.updates.one : t.updates.all}
          </Button>
        )}
      </footer>
    </>
  );
};

interface VersionProps {
  index: number;
  title: string;
  tag: string;
  installed: string;
  /** The version to install, or null when this one is the last. */
  latest: string | null;
  /** Whether the new versions have been looked for. */
  known: boolean;
  progress: number | null;
  /** What is being done now. */
  step: string | null;
  problem?: Problem | null;
  language: Language;
}

const Version = (props: VersionProps) => {
  const { index, title, tag, installed, latest, known, progress, step, problem, language } = props;
  const t = texts[language];
  return (
    <li className="hub-row" style={{ '--i': index } as React.CSSProperties}>
      <div className="hub-row__head">
        <span className="hub-row__name">
          <strong>{title}</strong>
          {problem && !step ? <small className="hub-problem">{t.problem(problem, title)}</small> : <small>{tag}</small>}
        </span>
        <span className={cx('hub-version', latest && 'is-new')}>
          <strong>{latest ?? installed}</strong>
          <small>
            {step ? (
              <>
                <BusyCube /> {step}
              </>
            ) : latest ? (
              t.updates.from(installed)
            ) : known ? (
              t.updates.upToDate
            ) : (
              t.updates.installed
            )}
          </small>
        </span>
      </div>
      {progress !== null && <Progress value={progress} label={title} />}
    </li>
  );
};
