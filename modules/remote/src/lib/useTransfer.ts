import { useCallback, useEffect, useRef, useState } from 'react';
import { hub } from '@dendro/lib/hub';
import type { ToastTone } from '@dendro/lib/types';
import { remote, type Conflict, type Offer, type Progress } from './remote';
import type { Texts } from './texts';

export interface Transfer {
  sending: boolean;
  names: string[];
  progress: Progress | null;
}
interface Taken {
  folder: string;
  offers: Offer[];
}

/** One transfer at a time. It goes on when the user looks at another page. */
export const useTransfer = (t: Texts, notify: (tone: ToastTone, text: string) => void, say: (problem: unknown) => void) => {
  const [transfer, setTransfer] = useState<Transfer | null>(null);
  /** Files that already exist on the Mac, until the user has chosen. */
  const [taken, setTaken] = useState<Taken | null>(null);
  /** Counts the transfers that changed the Mac. */
  const [sent, setSent] = useState(0);
  const running = useRef(false);
  const busy = transfer !== null;
  useEffect(() => hub.busy(busy), [busy]);

  const run = useCallback(
    async (sending: boolean, names: string[], act: (follow: (progress: Progress) => void) => Promise<string | null>) => {
      if (running.current) return say('transfer');
      running.current = true;
      setTransfer({ sending, names, progress: null });
      try {
        // Several a second would only make the figures unreadable.
        let last = 0;
        const done = await act((progress) => {
          const now = performance.now();
          if (progress.done && progress.done < progress.total && now - last < 100) return;
          last = now;
          setTransfer((current) => current && { ...current, progress });
        });
        if (done) notify('ok', done);
      } catch (problem) {
        if (problem === 'cancelled') notify('info', t.files.stopped);
        else say(problem);
      } finally {
        running.current = false;
        setTransfer(null);
        // The first files may have arrived before the one that failed.
        if (sending) setSent((count) => count + 1);
      }
    },
    [notify, say, t],
  );

  const start = ({ folder, offers }: Taken, conflict: Conflict) =>
    run(true, offers.map(({ name }) => name), async (follow) => {
      await remote.send(folder, conflict, follow);
      return t.files.sent(offers.length);
    });

  /** Sends files dropped on the window, or lets the user choose some. */
  const send = async (folder: string, dropped: boolean) => {
    if (running.current) return say('transfer');
    try {
      const offers = await remote.offer(folder, dropped);
      if (!offers?.length) return;
      if (offers.some((offer) => offer.taken)) setTaken({ folder, offers });
      else await start({ folder, offers }, 'refuse');
    } catch (problem) {
      say(problem);
    }
  };
  const answer = (conflict: Conflict | null) => {
    setTaken(null);
    if (taken && conflict) void start(taken, conflict);
  };
  const receive = (folder: string, name: string) =>
    run(false, [name], async (follow) =>
      (await remote.receive(folder, name, follow)) ? t.files.received : null,
    );

  return { transfer, taken, sent, send, answer, receive, stop: () => void remote.stopTransfer().catch(say) };
};
