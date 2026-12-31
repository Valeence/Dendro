import { useState } from 'react';
import { Button, Dialog, Field, TextButton, useRetained } from '@dendro/components/ui';
import type { ToastTone } from '@dendro/lib/types';
import { remote, type Mac, type State } from './lib/remote';
import type { Problem, Texts } from './lib/texts';

interface SettingsProps {
  t: Texts;
  mac: Mac;
  notify: (tone: ToastTone, text: string) => void;
  say: (problem: unknown) => void;
  onChange: (state: State) => void;
}

export const Settings = ({ t, mac, notify, say, onChange }: SettingsProps) => {
  const words = t.settings;
  /** The server a WireGuard file leads to, until the user has confirmed where the Mac is. */
  const [way, setWay] = useState<string | null>(null);
  const [target, setTarget] = useState('');
  const [forgetting, setForgetting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const shown = useRetained(way);

  const pick = async () => {
    try {
      const found = await remote.outsidePick();
      if (!found) return;
      setTarget(found.target);
      setProblem(null);
      setWay(found.endpoint);
    } catch (code) {
      say(code);
    }
  };
  const run = async (act: () => Promise<State>, fail: (code: unknown) => void, done?: string) => {
    setBusy(true);
    try {
      onChange(await act());
      if (done) notify('ok', done);
      return true;
    } catch (code) {
      fail(code);
      return false;
    } finally {
      setBusy(false);
    }
  };
  const keep = async (event: React.FormEvent) => {
    event.preventDefault();
    if (busy || !target.trim()) return;
    setProblem(null);
    const fail = (code: unknown) => setProblem(t.problems[code as Problem] ?? t.problems.settings);
    if (await run(() => remote.outsideKeep(target.trim()), fail, words.kept)) setWay(null);
  };

  return (
    <div className="dm-scroll dr-settings">
      <h2>{words.title}</h2>
      <dl>
        {(
          [
            [words.address, mac.address],
            [words.user, mac.user],
            [words.fingerprint, mac.fingerprint],
          ] as const
        ).map(([name, value]) => (
          <div className="dm-row" key={name}>
            <dt>{name}</dt>
            <dd className={value === mac.fingerprint ? 'dr-print' : undefined}>{value}</dd>
          </div>
        ))}
      </dl>
      <div className="dm-row">
        <div className="dm-row__text">
          <strong>{words.outside}</strong>
          <small>{mac.outside ? words.outsideOn(mac.outside) : words.outsideHint}</small>
        </div>
        {mac.outside ? (
          <Button size="sm" busy={busy} onClick={() => void run(remote.outsideForget, say, words.removed)}>
            {words.remove}
          </Button>
        ) : (
          <Button size="sm" onClick={pick}>
            {words.choose}
          </Button>
        )}
      </div>
      <div className="dm-row">
        <div className="dm-row__text">
          <strong>{words.forget}</strong>
          <small>{words.forgetHint}</small>
        </div>
        <TextButton onClick={() => setForgetting(true)}>{words.forgetYes}</TextButton>
      </div>

      <Dialog open={way !== null} onClose={() => setWay(null)} locked={busy} label={words.outside}>
        <form className="dr-ask" onSubmit={keep}>
          <h2>{words.outsideTitle}</h2>
          <p>{words.outsideBody(shown ?? '')}</p>
          <Field label={words.address} maxLength={64} value={target} onChange={(event) => setTarget(event.target.value)} />
          {problem && (
            <p className="dr-problem" role="alert">
              {problem}
            </p>
          )}
          <div className="dr-ask__foot">
            <Button disabled={busy} onClick={() => setWay(null)}>
              {t.cancel}
            </Button>
            <Button type="submit" variant="primary" busy={busy} disabled={!target.trim()}>
              {words.keep}
            </Button>
          </div>
        </form>
      </Dialog>
      <Dialog open={forgetting} onClose={() => setForgetting(false)} locked={busy} label={t.mac}>
        <div className="dr-ask">
          <h2>{words.forgetTitle}</h2>
          <p>{words.forgetBody}</p>
          <div className="dr-ask__foot">
            <Button disabled={busy} data-autofocus onClick={() => setForgetting(false)}>
              {t.cancel}
            </Button>
            <Button variant="primary" busy={busy} onClick={() => void run(remote.forget, say)}>
              {words.forgetYes}
            </Button>
          </div>
        </div>
      </Dialog>
    </div>
  );
};
