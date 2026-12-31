// The home page: the modules that exist, and what can be done with each of them.
import React, { useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { IconChevronDown } from '@dendro/components/icons';
import { Button, BusyCube, TextButton, cx } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import { megabytes } from '../lib/format';
import { store, type ModuleEntry, type Store } from '../lib/store';
import { texts, type Texts } from '../lib/texts';
import { isOutdated } from '../lib/updates';
import { Progress } from './Progress';

interface ModulesProps {
  state: Store;
  language: Language;
  /** The module whose details are shown. */
  selected: ModuleEntry | undefined;
  onSelect: (id: string) => void;
  onOpen: (route: string) => void;
}

export const Modules = ({ state, language, selected, onSelect, onOpen }: ModulesProps) => {
  const t = texts[language];
  const { modules } = state;
  const welcome = modules.every((entry) => !entry.installed);
  const searching = state.checking || (state.checked === null && state.problem === null);
  return (
    <>
      <header className="hub-head">
        <h1>{welcome ? t.modules.welcome : t.modules.title}</h1>
        {modules.length > 0 && <p>{welcome ? t.modules.start : t.modules.lead}</p>}
      </header>
      {modules.length > 0 ? (
        <ul className="hub-list">
          {modules.map((entry, index) => (
            <Module
              key={entry.id}
              entry={entry}
              index={index}
              language={language}
              open={entry === selected}
              only={modules.length === 1}
              onSelect={onSelect}
              onOpen={onOpen}
            />
          ))}
        </ul>
      ) : searching ? (
        <p className="hub-search">
          <BusyCube /> {t.modules.searching}
        </p>
      ) : (
        <div className="hub-empty">
          <p className={cx(state.problem && 'hub-problem')}>
            {state.problem ? t.problem(state.problem) : t.modules.none}
          </p>
          <Button variant="primary" onClick={store.check}>
            {t.retry}
          </Button>
        </div>
      )}
    </>
  );
};

/** What the closed row says at its end. */
const summary = (entry: ModuleEntry, t: Texts, language: Language): string => {
  if (entry.step === 'download') return t.steps.download(Math.round(entry.progress * 100));
  if (entry.step) return t.steps[entry.step];
  if (entry.problem) return t.modules.problem;
  if (isOutdated(entry)) return t.modules.available(entry.latest!);
  return entry.installed ? t.modules.installed : megabytes(entry.size, language);
};

interface ModuleProps {
  entry: ModuleEntry;
  index: number;
  language: Language;
  open: boolean;
  /** Alone in the list, a module stays open. */
  only: boolean;
  onSelect: (id: string) => void;
  onOpen: (route: string) => void;
}

const Module = ({ entry, index, language, open, only, onSelect, onOpen }: ModuleProps) => {
  const t = texts[language];
  const { title, tag, body } = entry[language];
  const details = `module-${entry.id}`;
  const head = (
    <>
      <span className="hub-row__name">
        <strong>{title}</strong>
        <small>{tag}</small>
      </span>
      <span className={cx('hub-row__state', !entry.step && entry.problem && 'hub-problem')}>
        {entry.step && <BusyCube />}
        {summary(entry, t, language)}
        {!only && <IconChevronDown size={14} />}
      </span>
    </>
  );
  return (
    <li className={cx('hub-row', open && 'is-open')} style={{ '--i': index } as React.CSSProperties}>
      {only ? (
        <div className="hub-row__head">{head}</div>
      ) : (
        <button
          type="button"
          className="hub-row__head"
          aria-expanded={open}
          aria-controls={details}
          onClick={() => onSelect(entry.id)}
        >
          {head}
        </button>
      )}
      <div className="hub-fold" id={details}>
        <div>
          <div className="hub-row__details">
            <p>{body}</p>
            <p className="hub-row__facts">
              {t.modules.version(entry.installed ?? entry.latest ?? '')}
              {entry.installed && entry.size > 0 && <span>{megabytes(entry.size, language)}</span>}
            </p>
            {entry.problem && !entry.step && <p className="hub-problem">{t.problem(entry.problem, title)}</p>}
            <Actions entry={entry} title={title} t={t} onOpen={onOpen} />
          </div>
        </div>
      </div>
      {entry.step === 'download' && <Progress value={entry.progress} label={title} />}
    </li>
  );
};

interface ActionsProps {
  entry: ModuleEntry;
  title: string;
  t: Texts;
  onOpen: (route: string) => void;
}

const Actions = ({ entry, title, t, onOpen }: ActionsProps) => {
  const [confirming, setConfirming] = useState(false);
  const root = useRef<HTMLDivElement | null>(null);
  const { id, installed, problem } = entry;
  const outdated = isOutdated(entry);
  // The module can still be used while its update is downloading.
  const locked = entry.step === 'install' || entry.step === 'remove';

  const keep = () => {
    flushSync(() => setConfirming(false));
    root.current?.querySelector<HTMLElement>('.dc-textbtn')?.focus();
  };

  if (confirming) {
    return (
      <div
        className="hub-actions hub-confirm"
        ref={root}
        role="group"
        aria-label={t.modules.confirm(title)}
        onKeyDown={(event) => {
          if (event.key === 'Escape') keep();
        }}
      >
        <p>
          <strong>{t.modules.confirm(title)}</strong>
          {t.modules.kept(id)}
        </p>
        <Button
          variant="primary"
          onClick={() => {
            flushSync(() => setConfirming(false));
            // Every button is disabled during the removal.
            root.current?.focus();
            store.remove(id);
          }}
        >
          {t.modules.remove}
        </Button>
        <Button autoFocus onClick={keep}>
          {t.modules.cancel}
        </Button>
      </div>
    );
  }

  const install = () => store.install(id);
  const show = () => onOpen(id);
  const [label, run] =
    problem === 'newer'
      ? [t.modules.updateDendro, () => onOpen('updates')]
      : !installed
        ? [problem ? t.retry : t.modules.install, install]
        : problem === 'stopped'
          ? [t.restart, () => store.restart(id)]
          : [t.modules.open, show];
  return (
    <div className="hub-actions" ref={root} tabIndex={-1}>
      {/* The hover effect copies the label, so another label needs another button. */}
      <Button key={label} variant="primary" disabled={locked || (!installed && entry.step !== null)} onClick={run}>
        {label}
      </Button>
      {problem === 'newer'
        ? installed && <Button onClick={show}>{t.modules.open}</Button>
        : outdated && (
            <Button disabled={entry.step !== null} onClick={install}>
              {t.modules.update}
            </Button>
          )}
      {installed && (
        <TextButton disabled={entry.step !== null} onClick={() => setConfirming(true)}>
          {t.modules.remove}
        </TextButton>
      )}
    </div>
  );
};
