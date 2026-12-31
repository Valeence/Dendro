import React, { useRef, useState } from 'react';
import { IconCheck, IconRetry, IconSearch, IconUpdates, IconWarning } from '@dendro/components/icons';
import { BusyCube, Button, Segmented, TextButton, cx } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import { Confirm, type Question } from './Confirm';
import { Operation } from './Operation';
import { MOST, components, type Found, type Offer, type Outcome, type State } from './lib/components';
import { dayAndTime, driverVersion, longDate, plain } from './lib/format';
import type { Texts } from './lib/texts';

interface DriversProps {
  t: Texts;
  language: Language;
  state: State;
  /** Their keys. */
  chosen: string[];
  onChoose: (keys: string[]) => void;
  run: (command: Promise<unknown>) => void;
}

type Tab = 'search' | 'installed' | 'history';

export const Drivers = ({ t, language, state, chosen, onChoose, run }: DriversProps) => {
  const [tab, setTab] = useState<Tab>('search');
  const [question, setQuestion] = useState<Question | null>(null);
  const origin = useRef<Element | null>(null);

  const { phase, found } = state;
  // A new search gives new keys, so what was chosen before no longer counts.
  const offers = found && !found.partial && !found.restart ? found.offers.filter((offer) => offer.key) : [];
  const chosenOffers = offers.filter((offer) => chosen.includes(offer.key));

  const search = () => {
    setTab('search');
    run(components.search());
  };
  const ask = (next: Question, from: Element) => {
    origin.current = from;
    setQuestion(next);
  };
  const answer = () => {
    setQuestion(null);
    if (question?.kind === 'install') run(components.install(question.drivers.map((driver) => driver.key)));
    else if (question) run(components.goBack(question.drivers[0].key));
    setTab('search');
  };

  if (phase === 'installing' || phase === 'returning') {
    return <Operation t={t} returning={phase === 'returning'} progress={state.progress} />;
  }
  return (
    <>
      <div className="dk-bar">
        <h2>{t.drivers}</h2>
        <Segmented
          label={t.drivers}
          value={tab}
          options={(['search', 'installed', 'history'] as const).map((value) => ({ value, label: t.tabs[value] }))}
          onChange={setTab}
        />
      </div>
      {tab === 'search' && (
        <>
          {state.outcome && phase === 'idle' && <Result t={t} outcome={state.outcome} />}
          <Search
            t={t}
            state={state}
            offers={offers}
            chosen={chosenOffers}
            onChoose={(list) => onChoose(list.map((offer) => offer.key))}
            onSearch={search}
            onInstall={(from) =>
              ask(
                {
                  kind: 'install',
                  drivers: chosenOffers.map((offer) => ({
                    key: offer.key,
                    name: nameOf(offer, t),
                    change: change(offer, t),
                  })),
                },
                from,
              )
            }
          />
        </>
      )}
      {tab === 'installed' && (
        <Rows key="installed" empty={state.installed.length ? '' : t.installedNothing}>
          {state.installed.map((driver) => (
            <div className="dm-row" key={driver.key}>
              <div className="dm-row__text">
                <strong>{plain(driver.name) || t.unnamed}</strong>
                <small>
                  {[driverVersion(driver.version, driver.provider), longDate(driver.date, language)]
                    .filter(Boolean)
                    .join(' · ')}
                </small>
              </div>
              <TextButton
                disabled={phase !== 'idle'}
                onClick={(event) =>
                  ask(
                    {
                      kind: 'return',
                      drivers: [
                        {
                          key: driver.key,
                          name: plain(driver.name) || t.unnamed,
                          change: driverVersion(driver.version, driver.provider),
                        },
                      ],
                    },
                    event.currentTarget,
                  )
                }
              >
                {t.goBack}
              </TextButton>
            </div>
          ))}
        </Rows>
      )}
      {tab === 'history' && (
        <Rows key="history" empty={state.history.length ? '' : t.historyNothing}>
          {state.history.map((entry, index) => {
            const worked = entry.outcome === 'done' || entry.outcome === 'restart';
            const word = !entry.outcome
              ? t.notStarted
              : worked && entry.kind === 'return'
                ? t.returnedShort
                : t.ends[entry.outcome];
            return (
              <div className="dm-row" key={index}>
                <div className="dm-row__text">
                  <strong>{plain(entry.name) || t.unnamed}</strong>
                  <small>
                    {[word, entry.kind === 'install' && worked && driverVersion(entry.to, entry.name), dayAndTime(entry.at, language)]
                      .filter(Boolean)
                      .join(' · ')}
                  </small>
                </div>
                {entry.backup && (
                  <TextButton onClick={() => run(components.openBackup(entry.backup!))}>{t.openBackup}</TextButton>
                )}
              </div>
            );
          })}
        </Rows>
      )}
      <Confirm t={t} question={question} origin={() => origin.current} onClose={() => setQuestion(null)} onConfirm={answer} />
    </>
  );
};

const nameOf = (offer: Offer, t: Texts) => plain(offer.device || offer.title) || t.unnamed;
const change = (offer: Offer, t: Texts) =>
  `${offer.from ? driverVersion(offer.from, offer.maker) : t.newDriver} → ${driverVersion(offer.to, offer.maker)}`;

const Rows = ({ empty, children }: { empty: string; children: React.ReactNode }) => (
  <div className="dm-scroll">
    <div className="dk-rows">{empty ? <p className="dk-quiet">{empty}</p> : children}</div>
  </div>
);

/** How the last operation ended. */
const Result = ({ t, outcome }: { t: Texts; outcome: Outcome }) => {
  const { kind, status, done, of, restart } = outcome;
  const good = kind === 'return' ? done > 0 : done === of;
  const title =
    kind === 'return'
      ? good
        ? t.returned
        : t.notReturned
      : good
        ? t.installedAll(done)
        : done
          ? t.installedSome(done, of)
          : status === 'installation' || status === 'lost'
            ? t.stoppedInstall
            : t.installedNone;
  const text = good ? restart && t.restartLater : t.stops[status];
  return (
    <div className={cx('dk-result', good && 'is-good')} role="status">
      {good ? <IconCheck size={18} /> : <IconWarning size={18} />}
      <div>
        <strong>{title}</strong>
        {text && <p>{text}</p>}
      </div>
    </div>
  );
};

/** A page with one thing to say, and one thing to do about it. */
const Message = (props: { icon: React.ReactNode; title: string; text: string; children?: React.ReactNode }) => (
  <div className="dk-message">
    <span className="dk-icon dk-icon--large">{props.icon}</span>
    <h2>{props.title}</h2>
    <p>{props.text}</p>
    {props.children}
  </div>
);

interface SearchProps {
  t: Texts;
  state: State;
  /** Those that can be installed. */
  offers: Offer[];
  chosen: Offer[];
  onChoose: (offers: Offer[]) => void;
  onSearch: () => void;
  onInstall: (from: Element) => void;
}

const Search = ({ t, state, offers, chosen, onChoose, onSearch, onInstall }: SearchProps) => {
  const { phase, found, failure, outcome } = state;
  const again = (
    <Button icon={<IconRetry size={15} />} onClick={onSearch}>
      {t.again}
    </Button>
  );
  if (phase === 'searching') {
    return <Message icon={<BusyCube />} title={t.searchingTitle} text={t.searchingHint} />;
  }
  if (failure) {
    const code = `0x${failure.code.toString(16).toUpperCase().padStart(8, '0')}`;
    return (
      <Message icon={<IconWarning size={20} />} title={t.failed} text={t.causes[failure.cause]}>
        <Button variant="primary" icon={<IconRetry size={15} />} onClick={onSearch}>
          {t.retry}
        </Button>
        {failure.code !== 0 && <small>{t.code(code)}</small>}
      </Message>
    );
  }
  if (!found) {
    return (
      <Message icon={<IconUpdates size={20} />} title={t.start} text={t.startHint}>
        <Button variant={outcome ? 'quiet' : 'primary'} icon={<IconSearch size={15} />} onClick={onSearch}>
          {t.search}
        </Button>
      </Message>
    );
  }
  if (found.restart || found.partial) {
    return (
      <Message
        icon={<IconWarning size={20} />}
        title={found.restart ? t.restart : t.partial}
        text={found.restart ? t.restartHint : t.partialHint}
      >
        {again}
      </Message>
    );
  }
  const aside = asideOf(found, t);
  if (!offers.length && !aside.length) {
    return (
      <Message icon={<IconCheck size={20} />} title={t.none} text={t.noneHint}>
        {again}
      </Message>
    );
  }

  const toggle = (offer: Offer) =>
    onChoose(
      chosen.includes(offer)
        ? chosen.filter((other) => other !== offer)
        : [...chosen.filter((other) => other.place !== offer.place), offer],
    );
  const full = chosen.length >= MOST;
  return (
    <>
      <div className="dm-scroll">
        <div className="dk-rows">
          {offers.length === 0 && <p className="dk-quiet">{t.nothingHere}</p>}
          {offers.map((offer) => {
            const checked = chosen.includes(offer);
            const replaces = chosen.some((other) => other.place === offer.place);
            return (
              <label className="dm-row dk-offer" key={offer.key}>
                <input
                  type="checkbox"
                  checked={checked}
                  disabled={full && !checked && !replaces}
                  onChange={() => toggle(offer)}
                />
                <span className="dk-check" aria-hidden="true">
                  <IconCheck size={12} />
                </span>
                <span className="dm-row__text">
                  <strong>{nameOf(offer, t)}</strong>
                  <small>{change(offer, t)}</small>
                </span>
                {offer.optional && <span className="dk-mark">{t.optional}</span>}
              </label>
            );
          })}
          {aside.length > 0 && <h3 className="dk-aside">{t.setAside}</h3>}
          {aside.map(([name, why], index) => (
            <div className="dm-row dk-row--aside" key={index}>
              <div className="dm-row__text">
                <strong>{name}</strong>
                <small>{why}</small>
              </div>
            </div>
          ))}
        </div>
      </div>
      <footer className="dm-foot">
        {offers.length > 0 && (
          <Button variant="primary" disabled={!chosen.length} onClick={(event) => onInstall(event.currentTarget)}>
            {t.install}
          </Button>
        )}
        <span className="dm-foot__space dk-count">{offers.length > 0 && (full ? t.most(MOST) : t.chosen(chosen.length))}</span>
        <TextButton onClick={onSearch}>{t.again}</TextButton>
      </footer>
    </>
  );
};

/** What cannot be installed from here, and why. */
const asideOf = (found: Found, t: Texts): [string, string][] => [
  ...found.missing.map((name): [string, string] => [plain(name) || t.unnamed, t.missing]),
  ...found.offers.flatMap((offer): [string, string][] => (offer.reason ? [[nameOf(offer, t), t.reasons[offer.reason]]] : [])),
];
