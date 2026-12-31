import { useLayoutEffect, useState } from 'react';
import { CubeStage } from '@dendro/components/CubeStage';
import { Button, Dialog, Field, useRetained } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import type { ToastTone } from '@dendro/lib/types';
import { Invite } from './Invite';
import { splitAccount } from './lib/format';
import { remote, type State } from './lib/remote';
import type { Problem, Texts } from './lib/texts';

interface SetupProps {
  t: Texts;
  language: Language;
  notify: (tone: ToastTone, text: string) => void;
  say: (problem: unknown) => void;
  onAdded: (state: State) => void;
}
interface Found {
  address: string;
  user: string;
  fingerprint: string;
}

/** The first page: three steps, then the user confirms which Mac answered. */
export const Setup = ({ t, language, notify, say, onAdded }: SetupProps) => {
  const [address, setAddress] = useState('');
  const [user, setUser] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [found, setFound] = useState<Found | null>(null);
  const words = (code: unknown) => t.problems[code as Problem] ?? t.problems.ssh;

  const type = (set: (text: string) => void) => (event: React.ChangeEvent<HTMLInputElement>) => {
    const account = splitAccount(event.target.value);
    if (account) {
      setAddress(account.address);
      setUser(account.user);
    } else {
      set(event.target.value);
    }
  };
  const look = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setProblem(null);
    const mac = { address: address.trim(), user: user.trim() };
    try {
      setFound({ ...mac, fingerprint: await remote.look(mac.address) });
    } catch (code) {
      if (code !== 'cancelled') setProblem(words(code));
    } finally {
      setBusy(false);
    }
  };

  const steps = [
    { title: t.setup.one, hint: t.setup.oneHint },
    {
      title: t.setup.two,
      hint: t.setup.twoHint,
      content: <Invite t={t} language={language} notify={notify} />,
    },
    {
      title: t.setup.three,
      content: (
        <form className="dr-account" onSubmit={look}>
          <Field label={t.setup.address} placeholder="192.168.1.20" maxLength={120} value={address} onChange={type(setAddress)} />
          <Field label={t.setup.user} placeholder="marie" maxLength={120} value={user} onChange={type(setUser)} />
          <Button type="submit" variant="primary" busy={busy} disabled={!address.trim() || !user.trim()}>
            {t.setup.next}
          </Button>
          {problem && (
            <p className="dr-problem" role="alert">
              {problem}
            </p>
          )}
        </form>
      ),
    },
  ];
  return (
    <>
      <aside className="dm-side dr-welcome">
        <h1>{t.setup.title}</h1>
        <p className="dm-lead">{t.setup.lead}</p>
        <CubeStage form="cube" className="dr-welcome__cube" />
      </aside>
      <section className="dm-main">
        <ol className="dm-scroll dr-steps">
          {steps.map(({ title, hint, content }, index) => (
            <li key={title} style={{ '--i': index } as React.CSSProperties}>
              <span className="dr-steps__number" aria-hidden="true">
                {index + 1}
              </span>
              <div>
                <h2>{title}</h2>
                {hint && <p>{hint}</p>}
                {content}
              </div>
            </li>
          ))}
        </ol>
      </section>
      <Check t={t} language={language} found={found} notify={notify} say={say} words={words} onClose={() => setFound(null)} onAdded={onAdded} />
    </>
  );
};

interface CheckProps extends SetupProps {
  found: Found | null;
  words: (code: unknown) => string;
  onClose: () => void;
}

const Check = ({ t, language, found, notify, say, words, onClose, onAdded }: CheckProps) => {
  const shown = useRetained(found);
  /** The Mac is the right one, but does not know the key of this PC. */
  const [stranger, setStranger] = useState(false);
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  // Another Mac may be answering this time: its fingerprint is always shown first.
  useLayoutEffect(() => {
    if (found) setStranger(false);
  }, [found]);
  const close = () => {
    setPassword('');
    setProblem(null);
    if (busy) void remote.disconnect().catch(say);
    onClose();
  };
  const add = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!found || busy) return;
    setBusy(true);
    setProblem(null);
    try {
      onAdded(await remote.add({ ...found, password: password || null }));
    } catch (code) {
      if (code === 'key' && !stranger) setStranger(true);
      else if (code !== 'cancelled') setProblem(words(code));
    } finally {
      setPassword('');
      setBusy(false);
    }
  };
  return (
    <Dialog open={found !== null} onClose={close} locked={busy} label={t.check.label} className="dr-dialog">
      <form className="dr-ask" onSubmit={add}>
        <h2>{stranger ? t.check.keyTitle : t.check.title}</h2>
        <p>{stranger ? t.check.keyBody : t.check.body}</p>
        {stranger ? (
          <>
            <Invite t={t} language={language} notify={notify} />
            <Field
              label={t.check.password}
              type="password"
              autoComplete="off"
              maxLength={256}
              value={password}
              onChange={(event) => setPassword(event.target.value)}
            />
          </>
        ) : (
          <code className="dr-print">{shown?.fingerprint}</code>
        )}
        {problem && (
          <p className="dr-problem" role="alert">
            {problem}
          </p>
        )}
        <div className="dr-ask__foot">
          <Button onClick={close}>{t.cancel}</Button>
          <Button type="submit" variant="primary" busy={busy} data-autofocus={stranger ? undefined : ''}>
            {!stranger ? t.check.yes : password ? t.check.use : t.check.retry}
          </Button>
        </div>
      </form>
    </Dialog>
  );
};
