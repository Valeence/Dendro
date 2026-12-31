// What is sent to the Mac when its screen is used, and in which order.
interface At {
  /** From 0 to 1 on the image. */
  x: number;
  y: number;
}
export type Input =
  | ({ k: 'move' } & At)
  | ({ k: 'down' | 'up'; b: number; n: number } & At)
  | ({ k: 'scroll'; dx: number; dy: number } & At)
  | { k: 'key'; code: number; pressed: boolean; again?: boolean }
  | { k: 'text'; text: string }
  | { k: 'release' };

const inside = (value: number) => Math.min(1, Math.max(0, value));
export const place = (box: DOMRect, x: number, y: number): At => ({
  x: inside((x - box.left) / Math.max(1, box.width - 1)),
  y: inside((y - box.top) / Math.max(1, box.height - 1)),
});

const MOST = 64;
const WAITING = 256;

/** Sends in order, one message at a time. A place that was not sent yet is replaced by the next. */
export const outbox = (send: (inputs: Input[]) => Promise<void>, fail: (problem: unknown) => void) => {
  const waiting: Input[] = [];
  let sending = false;
  const flush = async () => {
    if (sending) return;
    sending = true;
    try {
      while (waiting.length) await send(waiting.splice(0, MOST));
    } catch (problem) {
      waiting.length = 0;
      fail(problem);
    } finally {
      sending = false;
    }
  };
  return (input: Input) => {
    if (input.k === 'move' && waiting[waiting.length - 1]?.k === 'move') waiting.pop();
    if (waiting.length >= WAITING) return;
    waiting.push(input);
    // Together with what happens at the same time.
    queueMicrotask(() => void flush());
  };
};

/** Cuts a text into parts the Mac accepts, never in the middle of a character. */
export const parts = (text: string): string[] => {
  const found: string[] = [];
  let part = '';
  // eslint-disable-next-line no-control-regex
  for (const letter of text.replace(/[\x00-\x1f\x7f-\x9f]/g, '')) {
    if (part.length + letter.length > MOST) {
      found.push(part);
      part = '';
    }
    part += letter;
  }
  return part ? [...found, part] : found;
};
