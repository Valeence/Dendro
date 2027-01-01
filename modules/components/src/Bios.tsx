import React, { useRef, useState } from 'react';
import { IconCheck, IconExternal, IconSearch } from '@dendro/components/icons';
import { BusyCube, Button, Dialog, TextButton } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import { IconChip } from './icons';
import { components, type Hardware, type Place, type Published } from './lib/components';
import { driveSize, longDate } from './lib/format';
import { makers, type Texts } from './lib/texts';

export type BiosState = ReturnType<typeof useBios>;

/** What was found and prepared, kept while the page shows something else. `run` says what went wrong. */
export const useBios = (run: (command: Promise<unknown>) => void) => {
  const [searching, setSearching] = useState(false);
  const [published, setPublished] = useState<Published | null>(null);
  const [places, setPlaces] = useState<Place[] | null>(null);
  /** The drive the file is being copied to. */
  const [copying, setCopying] = useState<Place | null>(null);
  /** The drive that holds the file. */
  const [ready, setReady] = useState<Place | null>(null);

  const look = () => run(components.biosPlaces().then(setPlaces));
  const search = () => {
    setSearching(true);
    run(
      components
        .biosSearch()
        .then((found) => {
          setPublished(found);
          setReady(null);
          if (found.standing === 'newer') look();
        })
        .finally(() => setSearching(false)),
    );
  };
  const prepare = (place: Place) => {
    setCopying(place);
    run(
      components
        .biosPrepare(published!.version, place.letter)
        .then(() => setReady(place))
        .finally(() => {
          setCopying(null);
          look();
        }),
    );
  };
  return { searching, published, places, copying, ready, look, search, prepare };
};

/** What there is to know about the BIOS, in a few words. */
export const biosStatus = ({ searching, published, copying, ready }: BiosState, board: Hardware['board'], t: Texts) => {
  if (searching) return t.searching;
  if (copying) return t.biosCopying;
  if (ready) return t.biosReadyShort;
  if (published?.standing === 'newer') return t.biosAvailable(published.version);
  if (published?.standing === 'same') return t.upToDate;
  return board.bios ? t.biosVersion(board.bios) : t.unknown;
};

interface BiosProps {
  t: Texts;
  language: Language;
  board: Hardware['board'];
  /** What the PC is called in « Carte mère ». */
  name: string;
  state: BiosState;
  /** Whether Windows is changing a driver. */
  busy: boolean;
  run: (command: Promise<unknown>) => void;
}

export const Bios = ({ t, language, board, name, state, busy, run }: BiosProps) => {
  const [asking, setAsking] = useState(false);
  const button = useRef<HTMLDivElement>(null);
  const { searching, published, copying, ready } = state;
  const facts: [string, string][] = [
    [t.bios, board.bios || t.unknown],
    [t.biosDate, longDate(board.biosDate, language)],
    [t.biosLatest, published ? [published.version, longDate(published.date, language)].filter(Boolean).join(' · ') : ''],
  ];
  return (
    <>
      <div className="dm-scroll">
        <div className="dk-view">
          <header className="dk-head">
            <span className="dk-icon dk-icon--large">
              <IconChip size={21} />
            </span>
            <div>
              <h2>{t.biosTab}</h2>
              {name && <p>{name}</p>}
            </div>
            {board.uefi && (
              <div className="dk-head__action" ref={button}>
                <Button variant="primary" disabled={busy || copying !== null} onClick={() => setAsking(true)}>
                  {t.biosRestart}
                </Button>
              </div>
            )}
          </header>
          <div className="dk-group">
            <dl>
              {facts
                .filter(([, value]) => value)
                .map(([label, value]) => (
                  <div key={label}>
                    <dt>{label}</dt>
                    <dd>{value}</dd>
                  </div>
                ))}
            </dl>
            {!board.uefi && <p className="dk-note">{t.biosNotUefi}</p>}
            {board.updates ? (
              <>
                {published && published.standing !== 'newer' && <p className="dk-note">{t.biosStandings[published.standing]}</p>}
                <Button size="sm" icon={<IconSearch size={14} />} disabled={searching || copying !== null} onClick={state.search}>
                  {searching ? t.searching : published ? t.again : t.biosSearch}
                </Button>
              </>
            ) : (
              <>
                <p className="dk-note">{board.support ? t.biosElsewhere : t.biosElsewhereUnknown}</p>
                {board.support && (
                  <Button
                    size="sm"
                    icon={<IconExternal size={14} />}
                    onClick={() => run(components.support(board.support!, language))}
                  >
                    {t.support(makers[board.support])}
                  </Button>
                )}
              </>
            )}
          </div>
          {published?.standing === 'newer' &&
            (ready ? (
              <Ready t={t} version={published.version} place={ready} />
            ) : (
              <Prepare t={t} language={language} version={published.version} state={state} />
            ))}
        </div>
      </div>
      <Dialog open={asking} onClose={() => setAsking(false)} origin={() => button.current} label={t.biosTab} className="dk-dialog">
        <div className="dk-confirm">
          <h2>{t.biosConfirm}</h2>
          <p className="dk-confirm__text">{t.biosConfirmHint}</p>
          {board.encrypted && <p className="dk-confirm__text">{t.biosEncrypted}</p>}
          <div className="dk-confirm__actions">
            <Button data-autofocus onClick={() => setAsking(false)}>
              {t.cancel}
            </Button>
            <Button
              variant="primary"
              disabled={!asking}
              onClick={() => {
                setAsking(false);
                run(components.biosRestart());
              }}
            >
              {t.biosConfirmed}
            </Button>
          </div>
        </div>
      </Dialog>
    </>
  );
};

const nameOf = (place: Place, t: Texts) => `${place.name || (place.kind === 'usb' ? t.biosUsb : t.drives.nvme)} (${place.letter}:)`;

interface PrepareProps {
  t: Texts;
  language: Language;
  version: string;
  state: BiosState;
}

/** The drives the file can go to. */
const Prepare = ({ t, language, version, state: { places, copying, look, prepare } }: PrepareProps) => (
  <div className="dk-group">
    <h3>{t.biosPrepare(version)}</h3>
    <p className="dk-note">{t.biosPrepareHint}</p>
    {places?.map((place) => (
      <div className="dm-row" key={place.letter}>
        <div className="dm-row__text">
          <strong>{nameOf(place, t)}</strong>
          <small>
            {[place.kind === 'usb' ? place.name && t.biosUsb : t.biosFolder, t.biosFree(driveSize(place.free, language))]
              .filter(Boolean)
              .join(' · ')}
          </small>
        </div>
        {copying?.letter === place.letter ? (
          <span className="dk-copying" role="status">
            <BusyCube />
            {t.biosCopying}
          </span>
        ) : (
          <TextButton disabled={copying !== null} onClick={() => prepare(place)}>
            {t.biosCopyHere}
          </TextButton>
        )}
      </div>
    ))}
    <div className="dk-places">
      <p>{places?.length === 0 ? t.biosNoPlace : t.biosOtherPlace}</p>
      <TextButton disabled={copying !== null} onClick={look}>
        {t.refresh}
      </TextButton>
    </div>
  </div>
);

/** What is left to do, by hand. */
const Ready = ({ t, version, place }: { t: Texts; version: string; place: Place }) => (
  <div className="dk-group dk-ready">
    <h3>
      <IconCheck size={18} />
      {t.biosReady(version)}
    </h3>
    <ol>
      {t.biosSteps(place.kind).map((step) => (
        <li key={step}>{step}</li>
      ))}
    </ol>
  </div>
);
