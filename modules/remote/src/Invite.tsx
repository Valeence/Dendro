import { useEffect, useState } from 'react';
import { IconCopy } from '@dendro/components/icons';
import { Button } from '@dendro/components/ui';
import type { Language } from '@dendro/lib/hub';
import type { ToastTone } from '@dendro/lib/types';
import { remote } from './lib/remote';
import type { Texts } from './lib/texts';

interface InviteProps {
  t: Texts;
  language: Language;
  notify: (tone: ToastTone, text: string) => void;
}

/** The command that lets this PC in, to paste on the Mac. */
export const Invite = ({ t, language, notify }: InviteProps) => {
  const [command, setCommand] = useState<string | null>(null);
  const [problem, setProblem] = useState(false);
  useEffect(() => {
    let live = true;
    remote.invite(language === 'fr').then(
      (text) => live && setCommand(text),
      () => live && setProblem(true),
    );
    return () => {
      live = false;
    };
  }, [language]);
  const copy = () =>
    navigator.clipboard.writeText(command ?? '').then(
      () => notify('ok', t.copied),
      () => notify('warn', t.copyRefused),
    );
  if (problem) return <p className="dr-problem">{t.problems.vault}</p>;
  return (
    <div className="dr-command">
      <code>{command}</code>
      <Button size="sm" icon={<IconCopy size={14} />} disabled={!command} onClick={copy}>
        {t.copy}
      </Button>
    </div>
  );
};
