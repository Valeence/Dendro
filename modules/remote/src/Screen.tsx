import { useEffect, useRef, useState } from 'react';
import { IconExpand, IconShrink } from '@dendro/components/icons';
import { Button, BusyCube, IconButton, Keys, Segmented, TextButton, cx } from '@dendro/components/ui';
import { isTauri } from '@dendro/lib/native';
import { TypeArea } from './TypeArea';
import { control } from './lib/control';
import { outbox, parts, type Input } from './lib/input';
import { play } from './lib/player';
import { desktop } from './lib/preview';
import { remote, type Picture, type Quality } from './lib/remote';
import type { Problem, Texts } from './lib/texts';

interface Shown extends Picture {
  ticket: number;
  control: boolean;
}

/** Each picture has its own, across the visits of this page. */
let ticket = 0;
/** 0 stands for the main one. */
const MAIN = 0;

export const Screen = ({ t }: { t: Texts }) => {
  const words = t.screen;
  const [mode, setMode] = useState<'control' | 'view'>('control');
  const [quality, setQuality] = useState<Quality>('smooth');
  const [starting, setStarting] = useState(false);
  const [shown, setShown] = useState<Shown | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const live = useRef(true);

  const start = async (display: number) => {
    const mine = (ticket += 1);
    setProblem(null);
    setStarting(true);
    try {
      const picture = await remote.screenStart(mine, { quality, control: mode === 'control', display });
      if (!live.current || mine !== ticket) return void remote.screenStop(mine);
      setShown({ ...picture, ticket: mine, control: mode === 'control' });
    } catch (code) {
      if (!live.current || mine !== ticket) return;
      setShown(null);
      setProblem(String(code));
    }
    setStarting(false);
  };
  const end = (code: unknown = null) => {
    void remote.screenStop(ticket);
    ticket += 1;
    setStarting(false);
    setShown(null);
    setProblem(code === null ? null : String(code));
  };
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
      void remote.screenStop(ticket);
    };
  }, []);

  if (shown) {
    return <Player key={shown.ticket} t={t} shown={shown} busy={starting} onDisplay={start} onEnd={end} />;
  }
  const missing = problem === 'screen-missing';
  return (
    <div className="dc-blank dr-screen">
      <h2>{missing ? words.missingTitle : words.title}</h2>
      <p>{missing ? words.missingBody : words.body}</p>
      {missing ? (
        <div className="dr-offline__acts">
          <Button variant="primary" onClick={() => void remote.screenHelp()}>
            {words.help}
          </Button>
          <Button busy={starting} onClick={() => void start(MAIN)}>
            {words.again}
          </Button>
        </div>
      ) : (
        <>
          <div className="dr-screen__choices">
            <Segmented
              label={words.mode}
              value={mode}
              options={[
                { value: 'control', label: words.control },
                { value: 'view', label: words.view },
              ]}
              onChange={setMode}
            />
            <Segmented
              label={words.quality}
              value={quality}
              options={[
                { value: 'smooth', label: words.smooth },
                { value: 'sharp', label: words.sharp },
              ]}
              onChange={setQuality}
            />
          </div>
          {problem && (
            <p className="dr-problem" role="alert">
              {t.problems[problem as Problem] ?? t.problems.screen}
            </p>
          )}
          <div className="dr-offline__acts">
            <Button variant="primary" busy={starting} onClick={() => void start(MAIN)}>
              {starting ? words.starting : words.start}
            </Button>
            {starting && <TextButton onClick={() => end()}>{t.cancel}</TextButton>}
          </div>
        </>
      )}
    </div>
  );
};

interface PlayerProps {
  t: Texts;
  shown: Shown;
  busy: boolean;
  onDisplay: (display: number) => Promise<void>;
  onEnd: (problem?: unknown) => void;
}

const Player = ({ t, shown, busy, onDisplay, onEnd }: PlayerProps) => {
  const words = t.screen;
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const field = useRef<HTMLTextAreaElement | null>(null);
  const emit = useRef<(input: Input) => void>(() => undefined);
  const [ready, setReady] = useState(false);
  const [full, setFull] = useState(false);
  const latest = useRef({ onEnd });
  latest.current = { onEnd };
  const { ticket: mine, width, height, control: acts } = shown;

  useEffect(() => {
    const image = canvas.current!;
    if (!isTauri) {
      desktop(image, width, height);
      setReady(true);
      return undefined;
    }
    return play({
      canvas: image,
      size: { width, height },
      next: () => remote.screenNext(mine),
      onFirst: () => setReady(true),
      onFail: (problem) => latest.current.onEnd(problem),
    });
  }, [mine, width, height]);

  useEffect(() => {
    if (!ready || !acts || !canvas.current || !field.current) return undefined;
    emit.current = outbox(
      (inputs) => remote.screenInput(mine, inputs),
      (problem) => latest.current.onEnd(problem),
    );
    field.current.focus({ preventScroll: true });
    return control({
      canvas: canvas.current,
      field: field.current,
      emit: (input) => emit.current(input),
      onLeave: () => setFull(false),
    });
  }, [ready, acts, mine]);

  const filled = useRef(false);
  useEffect(() => {
    if (full === filled.current) return;
    filled.current = full;
    void remote.fullScreen(full).catch(() => undefined);
    field.current?.focus({ preventScroll: true });
  }, [full]);
  useEffect(
    () => () => {
      if (filled.current) void remote.fullScreen(false).catch(() => undefined);
    },
    [],
  );
  useEffect(() => {
    if (!full || acts) return undefined;
    const onKey = (event: KeyboardEvent) => event.key === 'Escape' && setFull(false);
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [full, acts]);

  const tools = (
    <>
      {shown.displays.length > 1 && (
        <Segmented
          label={t.tabs.screen}
          value={String(shown.display)}
          options={shown.displays.map(({ id }, index) => ({ value: String(id), label: words.display(index + 1) }))}
          onChange={(id) => void onDisplay(Number(id))}
        />
      )}
      <span className="dm-foot__space dr-player__hint">
        {full ? (
          <>
            <Keys shortcut={acts ? words.leaveControl : words.leaveView} /> {words.leave}
          </>
        ) : (
          acts && words.keys
        )}
      </span>
      <IconButton label={full ? words.window : words.full} onClick={() => setFull(!full)}>
        {full ? <IconShrink /> : <IconExpand />}
      </IconButton>
      <Button size="sm" onClick={() => onEnd()}>
        {words.stop}
      </Button>
    </>
  );
  return (
    <div className={cx('dr-player', full && 'is-full', acts && 'is-controlled')}>
      <div className="dr-player__stage">
        <canvas
          ref={canvas}
          style={{ '--shape': width / height } as React.CSSProperties}
          className={cx(ready && 'is-ready')}
        />
        {(!ready || busy) && (
          <p className="dr-player__wait">
            <BusyCube /> {words.starting}
          </p>
        )}
        {acts && (
          <TypeArea
            ref={field}
            label={words.keyboard}
            className="dr-player__field"
            onText={(text) => parts(text).forEach((part) => emit.current({ k: 'text', text: part }))}
          />
        )}
      </div>
      <footer className="dm-foot dr-player__tools">{tools}</footer>
    </div>
  );
};
