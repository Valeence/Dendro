import { Button, BusyCube, TextButton } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import type { ToastTone } from '@dendro/lib/types';
import { Invite } from './Invite';
import type { Mac } from './lib/remote';
import type { Problem, Texts } from './lib/texts';

interface OfflineProps {
  t: Texts;
  language: Language;
  mac: Mac;
  lost: boolean;
  trying: 'connect' | 'wake' | null;
  problem: string | null;
  notify: (tone: ToastTone, text: string) => void;
  onConnect: () => void;
  onWake: () => void;
  onCancel: () => void;
}

/** Stands in for the pages that need the Mac. */
export const Offline = ({ t, language, mac, lost, trying, problem, notify, onConnect, onWake, onCancel }: OfflineProps) => {
  if (trying) {
    return (
      <div className="dc-blank dr-offline">
        <BusyCube />
        <h2>{trying === 'wake' ? t.wakingTitle : t.connectingTitle}</h2>
        <p>{trying === 'wake' ? t.wakingBody : t.connectingBody}</p>
        <div className="dr-offline__acts">
          <TextButton onClick={onCancel}>{t.cancel}</TextButton>
        </div>
      </div>
    );
  }
  const [title, body] = problem
    ? [t.failedTitle, t.problems[problem as Problem] ?? t.problems.ssh]
    : lost
      ? [t.lostTitle, t.lostBody]
      : [t.offlineTitle, t.offlineBody];
  return (
    <div className="dc-blank dr-offline" role={problem || lost ? 'alert' : undefined}>
      <h2>{title}</h2>
      <p>{body}</p>
      {problem === 'key' && (
        <>
          <p>{t.setup.twoHint}</p>
          <Invite t={t} language={language} notify={notify} />
        </>
      )}
      <div className="dr-offline__acts">
        <Button variant="primary" onClick={onConnect}>
          {t.connect}
        </Button>
        {mac.wakes && problem !== 'changed' && problem !== 'key' && <Button onClick={onWake}>{t.wakeUp}</Button>}
      </div>
    </div>
  );
};
