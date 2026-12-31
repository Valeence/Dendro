import React, { useCallback, useEffect, useRef, useState } from 'react';
import type { PageProps } from '@dendro/components/ModulePage';
import { useToasts } from '@dendro/components/ModulePage';
import { Toasts } from '@dendro/components/ui';
import { FanView } from './FanView';
import { ReadingView } from './ReadingView';
import { Side } from './Side';
import { HISTORY, past, pc, watchPc, type PcState, type Problem, type Sample } from './lib/pc';
import { texts } from './lib/texts';

export const App = ({ language, present }: PageProps) => {
  const t = texts[language];
  const [state, setState] = useState<PcState | null>(null);
  /** The identifier of a reading, or the number of a fan. */
  const [choice, setChoice] = useState<string | number>('cpu');
  const history = useRef<Sample[] | null>(null);
  history.current ??= past();
  const { toasts, notify, dismiss } = useToasts();

  const say = useCallback(
    (problem: unknown, released = false) =>
      notify('warn', (t.problems[problem as Problem] ?? t.problems.start) + (released ? t.released : '')),
    [notify, t],
  );
  const latest = useRef(say);
  latest.current = say;

  useEffect(
    () =>
      watchPc(
        (next) => {
          const time = Date.now();
          history.current = [...(history.current ?? []), { time, state: next }].filter(
            (sample) => sample.time > time - HISTORY * 1000,
          );
          setState(next);
        },
        ({ problem, released }) => latest.current(problem, released),
      ),
    [],
  );

  const run = async (action: Promise<void>) => {
    try {
      await action;
      return true;
    } catch (problem) {
      latest.current(problem);
      // The curve runs all the same: it only could not be kept.
      return problem === 'settings';
    }
  };

  if (!present) return null;
  const fan = state?.fans.find(({ index }) => index === choice);
  const reading = state?.readings.find(({ id }) => id === choice) ?? state?.readings[0];
  return (
    <div className="dc-view dm-page dm-split">
      <Side
        t={t}
        state={state}
        chosen={fan ? fan.index : reading?.id}
        onChoose={setChoice}
        onConnect={() => void run(pc.connect())}
        onPawnio={() => void run(pc.pawnio())}
      />
      {state && fan ? (
        <FanView key={fan.index} t={t} state={state} fan={fan} history={history.current} run={run} />
      ) : (
        reading && <ReadingView key={reading.id} t={t} reading={reading} history={history.current} />
      )}
      <Toasts items={toasts} onDismiss={dismiss} />
    </div>
  );
};
