// The mouse and the keyboard of this PC, sent to the Mac while its screen is shown.
import { place, type Input } from './input';
import { macKey } from './macKeys';

/** The middle and the right button are the other way round on the Mac. */
const BUTTONS = [0, 2, 1];

interface Control {
  /** Where the mouse acts. */
  canvas: HTMLElement;
  /** Has the keyboard, and receives the letters. */
  field: HTMLTextAreaElement;
  emit: (input: Input) => void;
  /** Ctrl+Alt+End. */
  onLeave: () => void;
}

export const control = ({ canvas, field, emit, onLeave }: Control) => {
  const abort = new AbortController();
  const options = { signal: abort.signal, passive: false };
  /** The keys held, by their name on the PC. */
  const keys = new Map<string, number>();
  const buttons = new Set<number>();
  let click = { at: 0, x: 0, y: 0, button: -1, count: 1 };

  const release = () => {
    if (keys.size || buttons.size) emit({ k: 'release' });
    keys.clear();
    buttons.clear();
  };
  const at = (event: MouseEvent) => place(canvas.getBoundingClientRect(), event.clientX, event.clientY);
  const change = (event: PointerEvent) => {
    // The first press and the last release are events of their own; the others come as moves.
    BUTTONS.forEach((button, index) => {
      const bit = [1, 4, 2][index];
      const down = (event.buttons & bit) !== 0;
      if (down === buttons.has(button)) return;
      if (down) {
        const near = Math.hypot(event.clientX - click.x, event.clientY - click.y) < 6;
        const again = click.button === button && near && event.timeStamp - click.at < 470;
        click = {
          at: event.timeStamp,
          x: event.clientX,
          y: event.clientY,
          button,
          count: again ? (click.count % 3) + 1 : 1,
        };
        buttons.add(button);
      } else {
        buttons.delete(button);
      }
      emit({ k: down ? 'down' : 'up', b: button, n: click.count, ...at(event) });
    });
  };

  const on = <K extends keyof HTMLElementEventMap>(type: K, act: (event: HTMLElementEventMap[K]) => void) =>
    canvas.addEventListener(type, act, options);
  on('contextmenu', (event) => event.preventDefault());
  on('pointerdown', (event) => {
    event.preventDefault();
    if (!event.isPrimary) return;
    field.focus({ preventScroll: true });
    canvas.setPointerCapture(event.pointerId);
    change(event);
  });
  on('pointermove', (event) => {
    if (!event.isPrimary || !document.hasFocus()) return;
    emit({ k: 'move', ...at(event) });
    change(event);
  });
  on('pointerup', (event) => {
    event.preventDefault();
    if (event.isPrimary) change(event);
  });
  on('pointercancel', release);
  on('wheel', (event) => {
    event.preventDefault();
    const unit = event.deltaMode === 1 ? 18 : event.deltaMode === 2 ? canvas.clientHeight : 1;
    const step = (delta: number) => Math.min(2000, Math.max(-2000, Math.round(delta * unit)));
    emit({ k: 'scroll', dx: step(event.deltaX), dy: step(event.deltaY), ...at(event) });
  });

  field.addEventListener(
    'keydown',
    (event) => {
      event.stopPropagation();
      if (event.isComposing || event.key === 'Process' || event.key === 'Dead') return;
      if (event.ctrlKey && event.altKey && event.code === 'End') {
        event.preventDefault();
        release();
        onLeave();
        return;
      }
      if (event.key === 'AltGraph') {
        // Windows has just announced it as Ctrl, which must not stay held.
        event.preventDefault();
        release();
        return;
      }
      const alone = event.getModifierState('AltGraph') || !(event.ctrlKey || event.altKey || event.metaKey);
      // Written in the field, with its accents.
      if (alone && [...event.key].length === 1 && event.key !== ' ') return;
      event.preventDefault();
      const code = keys.get(event.code) ?? macKey(event);
      if (code === undefined || (keys.has(event.code) && !event.repeat)) return;
      keys.set(event.code, code);
      emit(event.repeat ? { k: 'key', code, pressed: true, again: true } : { k: 'key', code, pressed: true });
    },
    options,
  );
  field.addEventListener(
    'keyup',
    (event) => {
      event.stopPropagation();
      const code = keys.get(event.code);
      if (code === undefined) return;
      event.preventDefault();
      keys.delete(event.code);
      // The other key that means the same can still be held.
      if (![...keys.values()].includes(code)) emit({ k: 'key', code, pressed: false });
    },
    options,
  );
  field.addEventListener('blur', release, options);
  window.addEventListener('blur', release, options);
  return () => {
    release();
    abort.abort();
  };
};
