// Local text recognition with Tesseract.js (English and French). A single worker is created on first use
// and reused for the lifetime of the app. Jobs are queued so only one runs at a time.
import Tesseract from 'tesseract.js';
import { dataUrl } from './util';
import { prepareOcrImage } from './ocrImage';

let workerPromise: ReturnType<typeof Tesseract.createWorker> | null = null;

const getWorker = () => {
  if (!workerPromise) {
    workerPromise = Tesseract.createWorker('eng+fra', undefined, {
      workerPath: '/ocr/worker.min.js',
      corePath: '/ocr/core',
      langPath: '/ocr/tessdata/',
      workerBlobURL: false,
      gzip: true,
    }).catch((error) => {
      // Reset so the next job tries to create the worker again.
      workerPromise = null;
      throw error;
    }) as ReturnType<typeof Tesseract.createWorker>;
  }
  return workerPromise;
};

let queue: Promise<unknown> = Promise.resolve();

/** Words long enough to be searched, in lower case. */
const words = (text: string) => text.toLowerCase().match(/[\p{L}\p{N}]{3,}/gu) ?? [];

/** Returns the text found in a PNG or JPEG capture, or an empty string when there is none. */
export const recognizeText = (pngBase64: string): Promise<string> => {
  const job = queue.then(async () => {
    const image = await prepareOcrImage(dataUrl(pngBase64));
    const worker = await getWorker();
    const read = async (mode: Tesseract.PSM) => {
      await worker.setParameters({ tessedit_pageseg_mode: mode });
      const result = await worker.recognize(image);
      return result.data.text.replace(/\0/g, ' ').replace(/[ \t]+\n/g, '\n').trim();
    };
    // The first mode keeps the reading order, for example in columns, but misses text where windows
    // overlap or over a picture. The second finds it, in pieces, so only the lines it adds are kept.
    const text = await read(Tesseract.PSM.AUTO);
    const known = new Set(words(text));
    const missed = (await read(Tesseract.PSM.SPARSE_TEXT)).split('\n').filter((line) => words(line).some((word) => !known.has(word)));
    return [text, ...missed].join('\n').trim();
  });
  queue = job.catch(() => undefined);
  return job;
};
