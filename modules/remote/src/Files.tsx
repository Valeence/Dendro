import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  IconChevronRight,
  IconEdit,
  IconFolder,
  IconRetry,
  IconSaveAs,
  IconTrash,
} from '@dendro/components/icons';
import { Button, Dialog, Field, IconButton, TextButton, isDialogOpen, useRetained } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import { IconFile } from './icons';
import { bytes, date, join, sorted, trail } from './lib/format';
import { remote, watchDrag, type Entry, type Listing } from './lib/remote';
import type { Problem, Texts } from './lib/texts';
import type { Transfer } from './lib/useTransfer';

interface FilesProps {
  t: Texts;
  language: Language;
  /** Empty for the one of the user. */
  folder: string;
  onFolder: (path: string) => void;
  /** Changes once files were sent. */
  sent: number;
  transfer: Transfer | null;
  onSend: (folder: string, dropped: boolean) => Promise<void>;
  onReceive: (folder: string, name: string) => Promise<void>;
  onStop: () => void;
  say: (problem: unknown) => void;
}

type Ask = { kind: 'folder' } | { kind: 'rename' | 'remove'; name: string };

export const Files = ({ t, language, folder, onFolder, sent, transfer, onSend, onReceive, onStop, say }: FilesProps) => {
  const [listing, setListing] = useState<Listing | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [dots, setDots] = useState(false);
  const [over, setOver] = useState(false);
  const [ask, setAsk] = useState<Ask | null>(null);
  const turn = useRef(0);

  const load = useCallback(async () => {
    const mine = ++turn.current;
    try {
      const next = await remote.list(folder);
      if (mine !== turn.current) return;
      setListing(next);
      setProblem(null);
    } catch (code) {
      if (mine !== turn.current) return;
      setListing(null);
      setProblem(t.problems[code as Problem] ?? t.problems.files);
    }
  }, [folder, t]);
  useEffect(() => {
    void load();
    return () => {
      turn.current += 1;
    };
  }, [load, sent]);

  const path = listing?.path ?? folder;
  const drop = useRef({ path, onSend });
  drop.current = { path, onSend };
  useEffect(
    () =>
      watchDrag((step) => {
        const open = step !== 'out' && drop.current.path !== '' && !isDialogOpen();
        setOver(step === 'over' && open);
        if (step === 'drop' && open) void drop.current.onSend(drop.current.path, true);
      }),
    [],
  );

  const entries = useMemo(
    () => sorted((listing?.entries ?? []).filter(({ name }) => dots || !name.startsWith('.')), language),
    [listing, dots, language],
  );
  const steps = trail(path || '/', listing?.home ?? path);
  // The middle of a long path says the least.
  const cut = steps.length > 4 ? [steps[0], null, ...steps.slice(-2)] : steps;
  const act = useRef({ path, onFolder, onReceive });
  act.current = { path, onFolder, onReceive };
  const open = useCallback((entry: Entry) => {
    if (entry.folder) act.current.onFolder(join(act.current.path, entry.name));
    else if (!entry.other) void act.current.onReceive(act.current.path, entry.name);
  }, []);
  const done = transfer?.progress;

  return (
    <>
      <header className="dr-files__head">
        <nav className="dr-trail">
          {cut.map((step, index) =>
            step ? (
              <button
                key={step.path}
                type="button"
                title={step.name === '~' ? undefined : step.name}
                aria-current={index === cut.length - 1 || undefined}
                onClick={() => onFolder(step.path)}
              >
                {step.name === '~' ? t.files.home : step.name === '/' ? 'Mac' : step.name}
              </button>
            ) : (
              <span key="cut">…</span>
            ),
          )}
        </nav>
        <IconButton label={t.files.reload} onClick={() => void load()}>
          <IconRetry />
        </IconButton>
        <Button size="sm" disabled={!listing} onClick={() => setAsk({ kind: 'folder' })}>
          {t.files.newFolder}
        </Button>
        <Button size="sm" variant="primary" disabled={!listing || !!transfer} onClick={() => void onSend(path, false)}>
          {t.files.send}
        </Button>
      </header>
      <div className="dm-scroll dr-files" key={path}>
        {problem ? (
          <div className="dc-blank" role="alert">
            <p>{problem}</p>
          </div>
        ) : listing && entries.length === 0 ? (
          <div className="dc-blank">
            <p>{t.files.empty}</p>
          </div>
        ) : (
          <ul>
            {entries.map((entry, index) => (
              <Row key={entry.name} t={t} language={language} entry={entry} index={index} busy={!!transfer} onOpen={open} onAsk={setAsk} />
            ))}
          </ul>
        )}
      </div>
      <footer className="dm-foot dr-files__foot">
        {transfer ? (
          <>
            <div className="dr-transfer">
              <span className="dr-transfer__name">
                {(transfer.sending ? t.files.sending : t.files.receiving)(transfer.names[done?.file ?? 0])}
              </span>
              <span className="dr-transfer__size">
                {done && `${bytes(done.done, language)} / ${bytes(done.total, language)}`}
              </span>
              <span
                className="dr-bar"
                role="progressbar"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={done?.total ? Math.floor((done.done / done.total) * 100) : 0}
              >
                <span style={{ transform: `scaleX(${done?.total ? done.done / done.total : 0})` }} />
              </span>
            </div>
            <Button size="sm" onClick={onStop}>
              {t.cancel}
            </Button>
          </>
        ) : (
          listing && (
            <>
              <span className="dm-foot__space">
                {t.files.count(entries.length)}
                {listing.hidden > 0 && ` · ${t.files.left(listing.hidden)}`}
              </span>
              {listing.entries.some(({ name }) => name.startsWith('.')) && (
                <TextButton onClick={() => setDots(!dots)}>{dots ? t.files.hideDots : t.files.showDots}</TextButton>
              )}
            </>
          )
        )}
      </footer>
      {over && <div className="dr-drop">{t.files.drop}</div>}
      <AskDialog t={t} ask={ask} path={path} onClose={() => setAsk(null)} onDone={load} say={say} />
    </>
  );
};

interface RowProps {
  t: Texts;
  language: Language;
  entry: Entry;
  index: number;
  /** A transfer is under way. */
  busy: boolean;
  onOpen: (entry: Entry) => void;
  onAsk: (ask: Ask) => void;
}
const Row = memo(({ t, language, entry, index, busy, onOpen, onAsk }: RowProps) => (
  <li className="dr-file" style={{ '--i': index } as React.CSSProperties}>
    <button
      type="button"
      className="dr-file__open"
      title={entry.folder || entry.other ? entry.name : `${entry.name}\n${t.files.save}`}
      disabled={entry.other || (busy && !entry.folder)}
      onClick={() => onOpen(entry)}
    >
      {entry.folder ? <IconFolder size={17} /> : <IconFile size={17} />}
      <span className="dr-file__name">{entry.name}</span>
      <span className="dr-file__date">{entry.modified !== null && date(entry.modified, language)}</span>
      <span className="dr-file__size">
        {entry.folder ? <IconChevronRight size={13} /> : entry.size !== null && bytes(entry.size, language)}
      </span>
    </button>
    <span className="dr-file__acts">
      {!entry.folder && !entry.other && (
        <IconButton label={t.files.save} disabled={busy} onClick={() => onOpen(entry)}>
          <IconSaveAs />
        </IconButton>
      )}
      <IconButton label={t.files.rename} onClick={() => onAsk({ kind: 'rename', name: entry.name })}>
        <IconEdit />
      </IconButton>
      <IconButton
        label={t.files.remove}
        className="is-danger"
        onClick={() => onAsk({ kind: 'remove', name: entry.name })}
      >
        <IconTrash />
      </IconButton>
    </span>
  </li>
));
Row.displayName = 'Row';

interface AskDialogProps {
  t: Texts;
  ask: Ask | null;
  path: string;
  onClose: () => void;
  onDone: () => Promise<void>;
  say: (problem: unknown) => void;
}
const AskDialog = ({ t, ask, path, onClose, onDone, say }: AskDialogProps) => {
  const shown = useRetained(ask);
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (ask) setName(ask.kind === 'rename' ? ask.name : '');
  }, [ask]);

  const remove = shown?.kind === 'remove';
  const same = ask?.kind === 'rename' && name.trim() === ask.name;
  const go = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!ask || busy || (!remove && !name.trim())) return;
    if (same) return onClose();
    setBusy(true);
    try {
      if (ask.kind === 'folder') await remote.makeFolder(path, name.trim());
      else if (ask.kind === 'rename') await remote.rename(path, ask.name, name.trim());
      else await remote.remove(path, ask.name);
      onClose();
      await onDone();
    } catch (code) {
      say(code);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      open={ask !== null}
      onClose={onClose}
      locked={busy}
      label={remove ? t.files.remove : shown?.kind === 'rename' ? t.files.renameTitle : t.files.folderTitle}
    >
      <form className="dr-ask" onSubmit={go}>
        {remove ? (
          <>
            <h2>{t.files.removeTitle(shown.name)}</h2>
            <p>{t.files.removeBody}</p>
          </>
        ) : (
          <Field
            label={t.files.name}
            maxLength={255}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        )}
        <div className="dr-ask__foot">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" variant="primary" busy={busy} disabled={!remove && !name.trim()} data-autofocus={remove ? '' : undefined}>
            {remove ? t.files.remove : shown?.kind === 'rename' ? t.files.rename : t.files.create}
          </Button>
        </div>
      </form>
    </Dialog>
  );
};
