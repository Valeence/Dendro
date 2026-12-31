// Draws the video of the Mac's screen. The images are asked for one by one, and only while the
// decoder follows: a slow PC gets fewer of them instead of being further and further behind.
import { codecName } from './codec';

interface Play {
  canvas: HTMLCanvasElement;
  size: { width: number; height: number };
  /** The next image after its kind, `K` when it needs no other. */
  next: () => Promise<ArrayBuffer>;
  onFirst: () => void;
  onFail: (problem: unknown) => void;
}

const KEY = 75;
/** Images given to the decoder and not drawn yet. */
const AHEAD = 3;
/** The first images are kept until one is drawn, to try again without the graphics card. */
const REPLAY = 8;
const PATIENCE = 9000;

export const play = ({ canvas, size, next, onFirst, onFail }: Play): (() => void) => {
  const context = canvas.getContext('2d', { alpha: false, desynchronized: true });
  let decoder: VideoDecoder | null = null;
  let first: EncodedVideoChunk[] = [];
  let drawn = false;
  let software = false;
  let over = false;
  let count = 0;
  let wake: (() => void) | null = null;

  const stop = () => {
    over = true;
    window.clearTimeout(timer);
    wake?.();
    if (decoder && decoder.state !== 'closed') decoder.close();
    decoder = null;
  };
  const fail = (problem: unknown) => {
    if (over) return;
    stop();
    onFail(problem);
  };
  const timer = window.setTimeout(() => fail('screen-slow'), PATIENCE);

  const open = (codec: string) => {
    const mine = new VideoDecoder({
      output: (frame) => {
        if (!over && decoder === mine && context) {
          if (!drawn) {
            // The previous image stays until this one.
            canvas.width = size.width;
            canvas.height = size.height;
          }
          context.drawImage(frame, 0, 0, size.width, size.height);
          if (!drawn) {
            drawn = true;
            first = [];
            window.clearTimeout(timer);
            onFirst();
          }
        }
        frame.close();
        wake?.();
      },
      error: () => {
        if (over || decoder !== mine) return;
        // Some graphics cards announce sizes they cannot decode.
        if (drawn || software) return fail('screen-decoder');
        software = true;
        const again = first;
        try {
          open(codec);
          again.forEach((chunk) => decoder?.decode(chunk));
        } catch {
          fail('screen-decoder');
        }
      },
    });
    decoder = mine;
    mine.ondequeue = () => wake?.();
    mine.configure({
      codec,
      codedWidth: size.width,
      codedHeight: size.height,
      optimizeForLatency: true,
      hardwareAcceleration: software ? 'prefer-software' : 'prefer-hardware',
    });
  };

  const full = () => (decoder?.decodeQueueSize ?? 0) >= AHEAD || first.length >= REPLAY;

  const run = async () => {
    if (!context || typeof VideoDecoder === 'undefined') throw 'screen-decoder';
    while (!over) {
      while (full() && !over) {
        await new Promise<void>((resolve) => {
          wake = resolve;
        });
        wake = null;
      }
      if (over) return;
      const packet = new Uint8Array(await next());
      if (over) return;
      const key = packet[0] === KEY;
      const data = packet.subarray(1);
      if (!decoder) {
        const codec = key ? codecName(data) : null;
        if (!codec) throw 'screen';
        try {
          open(codec);
        } catch {
          throw 'screen-decoder';
        }
      }
      // Only the order counts: each image is drawn as soon as it is ready.
      const chunk = new EncodedVideoChunk({ type: key ? 'key' : 'delta', data, timestamp: (count += 1) });
      if (!drawn) first.push(chunk);
      try {
        decoder!.decode(chunk);
      } catch {
        throw 'screen-decoder';
      }
    }
  };
  void run().catch(fail);
  return stop;
};
