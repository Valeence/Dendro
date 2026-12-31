import { useCallback, useEffect, useRef, useState } from 'react';
import type { PageProps } from '@dendro/components/ModulePage';
import { useToasts } from '@dendro/components/ModulePage';
import { isTauri } from '@dendro/lib/native';
import { IconComputer, IconFolder, IconScreen } from '@dendro/components/icons';
import { Button, Dialog, TextButton, Toasts, cx, useRetained } from '@dendro/components/ui';
import { Files } from './Files';
import { Offline } from './Offline';
import { Overview } from './Overview';
import { Screen } from './Screen';
import { Settings } from './Settings';
import { Setup } from './Setup';
import { Terminal } from './Terminal';
import { IconSettings, IconTerminal } from './icons';
import { remote, watchState, type Metrics, type Power, type State } from './lib/remote';
import { texts, type Problem } from './lib/texts';
import { useTransfer } from './lib/useTransfer';

const TABS = [
  { id: 'overview', Icon: IconComputer },
  { id: 'files', Icon: IconFolder },
  { id: 'terminal', Icon: IconTerminal },
  { id: 'screen', Icon: IconScreen },
  { id: 'settings', Icon: IconSettings },
] as const;
type Tab = (typeof TABS)[number]['id'];

const asked = new URLSearchParams(location.search).get('page');
const first = TABS.find(({ id }) => id === asked)?.id ?? 'overview';

/** Quicker in a browser, whose Mac is not a real one: the curve is there to be looked at. */
const PAUSE = isTauri ? 5000 : 200;
/** Five minutes. */
const HISTORY = 60;

export const App = ({ language, present }: PageProps) => {
  const t = texts[language];
  const [state, setState] = useState<State | null>(null);
  const [tab, setTab] = useState<Tab>(first);
  /** What is being tried to reach the Mac. */
  const [trying, setTrying] = useState<'connect' | 'wake' | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [metrics, setMetrics] = useState<Metrics | null>(null);
  const [cpu, setCpu] = useState<number[]>([]);
  /** Kept here, so that the page of the files comes back where it was. */
  const [folder, setFolder] = useState('');
  const { toasts, notify, dismiss } = useToasts();

  const say = useCallback(
    (code: unknown) => {
      if (code !== 'cancelled') notify('warn', t.problems[code as Problem] ?? t.problems.ssh);
    },
    [notify, t],
  );
  const { transfer, taken, sent, send, answer, receive, stop } = useTransfer(t, notify, say);
  const latest = useRef({ say });
  latest.current = { say };

  /** The user chose to be disconnected, or stopped the Mac: do not insist. */
  const stay = useRef(false);
  const attempt = useRef(0);
  const reach = useCallback(async (how: 'connect' | 'wake') => {
    const mine = ++attempt.current;
    stay.current = false;
    setTrying(how);
    setProblem(null);
    try {
      setState(await remote[how]());
    } catch (code) {
      if (mine === attempt.current && code !== 'cancelled') setProblem(String(code));
    } finally {
      if (mine === attempt.current) setTrying(null);
    }
  }, []);

  useEffect(() => watchState(setState), []);
  useEffect(() => {
    if (!present) return;
    remote.state().then(
      (now) => {
        setState(now);
        if (now.mac && !now.connected && !now.lost && !stay.current) void reach('connect');
      },
      (code) => latest.current.say(code),
    );
  }, [present, reach]);

  const connected = state?.connected ?? false;
  useEffect(() => {
    if (!connected) {
      setMetrics(null);
      setCpu([]);
    }
  }, [connected]);
  useEffect(() => {
    if (!connected || !present) return undefined;
    let live = true;
    let timer = 0;
    const read = async () => {
      // A reading that fails is only a gap: the end of the connection is announced otherwise.
      const now = await remote.metrics().catch(() => null);
      if (!live) return;
      if (now) {
        setMetrics(now);
        if (now.cpu !== null) setCpu((past) => [...past, now.cpu!].slice(-HISTORY));
      }
      timer = window.setTimeout(read, PAUSE);
    };
    void read();
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [connected, present]);

  const leave = async () => {
    stay.current = true;
    attempt.current += 1;
    setTrying(null);
    setProblem(null);
    try {
      setState(await remote.disconnect());
    } catch (code) {
      say(code);
    }
  };
  const power = async (action: Power, password: string) => {
    await remote.power(action, password);
    stay.current = true;
    notify('ok', t.power.done[action]);
  };

  const conflict = useRetained(taken);
  // What was said meanwhile waits for the page to come back.
  if (!present) return null;
  const mac = state?.mac;
  const status = trying === 'wake' ? t.waking : trying ? t.connecting : !connected ? t.offline
    : state?.outside ? t.connectedOutside : t.connected;
  const done = transfer?.progress;
  const percent = done?.total ? Math.floor((done.done / done.total) * 100) : 0;

  return (
    <div className={cx('dc-view dm-page', mac ? 'dr-page' : 'dm-split')}>
      {state && !mac && (
        <Setup
          t={t}
          language={language}
          notify={notify}
          say={say}
          onAdded={(next) => {
            stay.current = false;
            setProblem(null);
            setTab('overview');
            setFolder('');
            setState(next);
          }}
        />
      )}
      {mac && (
        <>
          <aside className="dm-side dr-side">
            <h1 title={mac.name}>{mac.name || t.mac}</h1>
            <p className={cx('dr-status', trying && 'is-trying', connected && 'is-on')} role="status">
              {status}
            </p>
            <nav className="dr-tabs">
              {TABS.map(({ id, Icon }, index) => (
                <button
                  key={id}
                  type="button"
                  className="dm-item"
                  style={{ '--i': index } as React.CSSProperties}
                  aria-current={tab === id || undefined}
                  onClick={() => setTab(id)}
                >
                  <Icon size={17} />
                  <span className="dm-item__text">
                    <strong>{t.tabs[id]}</strong>
                  </span>
                  {id === 'files' && transfer && <span className="dr-count">{percent}&nbsp;%</span>}
                </button>
              ))}
            </nav>
            <div className="dr-side__foot">
              {connected && <TextButton onClick={leave}>{t.disconnect}</TextButton>}
            </div>
          </aside>
          <section className="dm-main dr-main">
            {tab === 'settings' ? (
              <Settings
                t={t}
                mac={mac}
                notify={notify}
                say={say}
                onChange={setState}
              />
            ) : !connected ? (
              <Offline
                t={t}
                language={language}
                mac={mac}
                lost={state!.lost}
                trying={trying}
                problem={problem}
                notify={notify}
                onConnect={() => void reach('connect')}
                onWake={() => void reach('wake')}
                onCancel={leave}
              />
            ) : tab === 'overview' ? (
              <Overview t={t} language={language} metrics={metrics} cpu={cpu} onPower={power} say={say} />
            ) : tab === 'files' ? (
              <Files
                t={t}
                language={language}
                folder={folder}
                onFolder={setFolder}
                sent={sent}
                transfer={transfer}
                onSend={send}
                onReceive={receive}
                onStop={stop}
                say={say}
              />
            ) : tab === 'terminal' ? (
              <Terminal t={t} say={say} />
            ) : (
              <Screen t={t} />
            )}
          </section>
        </>
      )}
      <Dialog open={taken !== null} onClose={() => answer(null)} label={t.files.send}>
        {conflict && (
          <Taken
            t={t}
            names={conflict.offers.filter((offer) => offer.taken).map(({ name }) => name)}
            onAnswer={answer}
          />
        )}
      </Dialog>
      <Toasts items={toasts} onDismiss={dismiss} />
    </div>
  );
};

interface TakenProps {
  t: (typeof texts)['fr'];
  names: string[];
  onAnswer: ReturnType<typeof useTransfer>['answer'];
}
const Taken = ({ t, names, onAnswer }: TakenProps) => (
  <div className="dr-ask">
    <h2>{t.files.takenTitle(names.length)}</h2>
    <p>{t.files.takenBody(names[0], names.length)}</p>
    <div className="dr-ask__foot">
      <Button onClick={() => onAnswer(null)}>{t.cancel}</Button>
      <Button onClick={() => onAnswer('replace')}>{t.files.replace}</Button>
      <Button variant="primary" data-autofocus onClick={() => onAnswer('both')}>
        {t.files.both}
      </Button>
    </div>
  </div>
);
