import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Button, BusyCube, Dialog, cx, isDialogOpen, useRetained } from '@dendro/components/ui';
import { TypeArea } from './TypeArea';
import { encode, pasted } from './lib/keys';
import { remote, type Frame, type Run } from './lib/remote';
import { typed } from './lib/typed';
import type { Texts } from './lib/texts';

const COLORS = [
  '#5c5a55', '#ff8d7e', '#8fd38a', '#e8c66a', '#7db4ff', '#d3a4f5', '#7fd4d6', '#d6d4cd',
  '#85827b', '#ffab9f', '#a9e3a4', '#f3d88b', '#a3caff', '#e3c1fa', '#a3e6e7', '#ffffff',
];
const color = (name: string | undefined) =>
  name === undefined ? undefined
    : name === 'ink' ? 'var(--text)'
      : name === 'paper' ? 'var(--bg)'
        : name[0] === '#' ? name : COLORS[Number(name)];

const LINE = 19;
const nothing: Run[] = [];

interface Size {
  /** Of one letter, in pixels. */
  cell: number;
  columns: number;
  rows: number;
}
interface TerminalProps {
  t: Texts;
  say: (problem: unknown) => void;
}

export const Terminal = ({ t, say }: TerminalProps) => {
  const [size, setSize] = useState<Size | null>(null);
  const [lines, setLines] = useState<Run[][]>([]);
  const [frame, setFrame] = useState<Frame | null>(null);
  const [ended, setEnded] = useState(false);
  /** Goes up to open the terminal again. */
  const [round, setRound] = useState(0);
  /** Several lines the Mac would run at once, until the user agrees. */
  const [paste, setPaste] = useState<string | null>(null);
  const root = useRef<HTMLDivElement | null>(null);
  const field = useRef<HTMLTextAreaElement | null>(null);
  const latest = useRef({ say, frame, size });
  latest.current = { say, frame, size };
  const write = useMemo(() => typed(remote.terminalWrite, (problem) => latest.current.say(problem)), []);

  useLayoutEffect(() => {
    const box = root.current;
    const ruler = box?.querySelector<HTMLElement>('.dr-term__ruler');
    if (!box || !ruler) return undefined;
    const measure = () => {
      const cell = ruler.getBoundingClientRect().width / 100;
      const style = getComputedStyle(box);
      const width = box.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
      const height = box.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
      if (!cell || width <= 0) return;
      setSize({ cell, columns: Math.max(10, Math.floor(width / cell)), rows: Math.max(4, Math.floor(height / LINE)) });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    return () => observer.disconnect();
  }, []);

  const ready = size !== null;
  useEffect(() => {
    if (!ready) return undefined;
    let live = true;
    const read = async () => {
      const { columns, rows } = latest.current.size!;
      await remote.terminalOpen(columns, rows);
      let seen = 0;
      while (live) {
        const next = await remote.terminalRead(seen);
        if (!live) return;
        if (!next) return setEnded(true);
        const all = seen === 0;
        seen = next.version;
        setFrame(next);
        setLines((past) => {
          const now = all || past.length !== next.rows ? Array<Run[]>(next.rows).fill(nothing) : [...past];
          for (const [row, line] of next.lines) now[row] = line;
          return now;
        });
        // Once per image is enough, whatever the Mac writes.
        await new Promise(requestAnimationFrame);
      }
    };
    read().catch((problem) => {
      if (!live) return;
      latest.current.say(problem);
      setEnded(true);
    });
    field.current?.focus({ preventScroll: true });
    return () => {
      live = false;
    };
  }, [ready, round]);
  useEffect(() => {
    // Refused until the terminal is open, which then takes the size of the moment.
    if (size) void remote.terminalResize(size.columns, size.rows).catch(() => undefined);
  }, [size]);

  const send = (text: string) => void write(text);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      const mine = target === field.current;
      if (isDialogOpen() || (!mine && target.closest('button, input, textarea, [tabindex]'))) return;
      if (event.isComposing || event.key === 'Process' || event.key === 'Dead') return;
      const { frame: now, size: grid } = latest.current;
      const alone = event.ctrlKey && !event.altKey && !event.metaKey;
      const letter = event.key.toLowerCase();
      const selected = !getSelection()?.isCollapsed;
      if (alone && letter === 'c' && (selected || event.shiftKey)) {
        // The browser copies; without a selection, the next Ctrl+C stops the program again.
        window.setTimeout(() => getSelection()?.removeAllRanges());
        return;
      }
      if (!mine) field.current?.focus({ preventScroll: true });
      if ((alone && letter === 'v') || (event.shiftKey && event.key === 'Insert')) return;
      if (event.shiftKey && (event.key === 'PageUp' || event.key === 'PageDown') && !now?.alternate) {
        event.preventDefault();
        void remote.terminalScroll((event.key === 'PageUp' ? 1 : -1) * ((grid?.rows ?? 2) - 1)).catch(() => undefined);
        return;
      }
      const bytes = encode(
        {
          key: event.key,
          ctrlKey: event.ctrlKey,
          altKey: event.altKey,
          shiftKey: event.shiftKey,
          metaKey: event.metaKey,
          altGraph: event.getModifierState('AltGraph'),
        },
        now?.app_cursor ?? false,
      );
      if (bytes === null) return;
      event.preventDefault();
      send(bytes);
    };
    const onPaste = (event: ClipboardEvent) => {
      if (event.target !== field.current) return;
      event.preventDefault();
      const text = event.clipboardData?.getData('text/plain') ?? '';
      const safe = latest.current.frame?.bracketed_paste ?? false;
      if (!text) return;
      if (!safe && /[\r\n]/.test(text.trimEnd())) setPaste(text);
      else send(pasted(text, safe));
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('paste', onPaste);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('paste', onPaste);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** What the wheel turned and that is not a whole line yet. */
  const turned = useRef(0);
  const wheel = (event: React.WheelEvent) => {
    turned.current += (event.deltaMode === 1 ? event.deltaY * LINE : event.deltaY) / LINE;
    const count = Math.trunc(turned.current);
    if (!count) return;
    turned.current -= count;
    if (frame?.alternate) {
      // These programs have no past to show, and move with the arrows.
      const arrow = `\x1b${frame.app_cursor ? 'O' : '['}${count < 0 ? 'A' : 'B'}`;
      send(arrow.repeat(Math.min(12, Math.abs(count))));
    } else {
      void remote.terminalScroll(-count).catch(() => undefined);
    }
  };

  const cell = size?.cell ?? 0;
  const [row, column] = frame?.cursor ?? [0, 0];
  const at = { left: column * cell, top: row * LINE };
  const shown = useRetained(paste);
  return (
    <div
      ref={root}
      className={cx('dr-term', ended && 'is-ended')}
      onWheel={wheel}
      onMouseUp={() => getSelection()?.isCollapsed && field.current?.focus({ preventScroll: true })}
    >
      <span className="dr-term__ruler" aria-hidden="true">
        {'M'.repeat(100)}
      </span>
      <div className="dr-term__grid">
        {lines.map((line, index) => (
          <Line key={index} line={line} cell={cell} />
        ))}
        {frame?.cursor && <span className="dr-term__cursor" style={{ ...at, width: cell, height: LINE }} />}
        <TypeArea ref={field} label={t.terminal.keyboard} className="dr-term__field" style={at} onText={send} />
      </div>
      {!frame && !ended && (
        <p className="dr-term__wait">
          <BusyCube /> {t.terminal.opening}
        </p>
      )}
      {ended ? (
        <div className="dr-term__note">
          <span>{t.terminal.ended}</span>
          <Button
            size="sm"
            onClick={() => {
              setEnded(false);
              setFrame(null);
              setLines([]);
              setRound(round + 1);
            }}
          >
            {t.terminal.reopen}
          </Button>
        </div>
      ) : (
        !!frame?.back && (
          <div className="dr-term__note">
            <Button
              size="sm"
              onClick={() => {
                void remote.terminalScroll(-frame.back).catch(() => undefined);
                field.current?.focus({ preventScroll: true });
              }}
            >
              {t.terminal.back}
            </Button>
          </div>
        )
      )}
      <Dialog open={paste !== null} onClose={() => setPaste(null)} label={t.tabs.terminal}>
        <div className="dr-ask">
          <h2>{t.terminal.checkTitle}</h2>
          <p>{t.terminal.checkBody}</p>
          <pre className="dr-paste">{shown}</pre>
          <div className="dr-ask__foot">
            <Button onClick={() => setPaste(null)}>{t.cancel}</Button>
            <Button
              variant="primary"
              data-autofocus
              onClick={() => {
                if (paste) send(pasted(paste, false));
                setPaste(null);
              }}
            >
              {t.terminal.checkYes}
            </Button>
          </div>
        </div>
      </Dialog>
    </div>
  );
};

const Line = memo(({ line, cell }: { line: Run[]; cell: number }) => (
  <div className="dr-term__line">
    {line.map((run, index) => (
      <span
        key={index}
        className={cx(run.bold && 'is-bold', run.dim && 'is-dim', run.italic && 'is-italic', run.underline && 'is-underlined')}
        // Each part has the width of its cells, so a letter of another font never shifts the next.
        style={{ width: run.cells * cell, color: color(run.ink), backgroundColor: color(run.paper) }}
      >
        {run.text}
      </span>
    ))}
  </div>
));
Line.displayName = 'Line';
