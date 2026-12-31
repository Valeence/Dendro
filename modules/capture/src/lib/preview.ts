// Browser preview (`npm run dev:capture`) for working on the interface without the desktop backend. A few
// read-only commands return sample data, and query parameters select the initial state:
//   ?setup=done        skip the first-run setup
//   ?view=library      open on a view (capture, library, queue, settings)
//   ?empty=1           start with an empty library
// `?lang=en` and `?tabs=` belong to the bar, see `@dendro/lib/hub`.
import day from '@dendro/brand/day.jpg';
import mark from '@dendro/brand/mark-128.png';
import night from '@dendro/brand/night.jpg';
import type { AppView, LibraryRecord, Settings } from './types';

const params = new URLSearchParams(typeof window === 'undefined' ? '' : window.location.search);

export const previewSettings = (settings: Settings): Settings => ({
  ...settings,
  setupDone: params.get('setup') === 'done' ? true : settings.setupDone,
});

export const previewView = (): AppView | null => {
  const view = params.get('view');
  return view === 'capture' || view === 'library' || view === 'queue' || view === 'settings' ? view : null;
};

const IMAGES: Array<{ url: string; width: number; height: number }> = [
  { url: day, width: 688, height: 352 },
  { url: night, width: 688, height: 352 },
  { url: mark, width: 128, height: 128 },
];

const SAMPLES: Array<[app: string, window: string, text: string]> = [
  ['Photos', 'Coucher de soleil.jpg', ''],
  ['Firefox', 'Météo de la semaine', 'Lundi 21° ensoleillé\nMardi 19° nuages\nMercredi 23° ensoleillé'],
  ['Discord', '#général', 'On se retrouve à 18 h ?\nOui, devant la gare'],
  ['Notepad', 'Liste de courses', 'Tomates\nPain\nFromage de chèvre'],
  ['EXCEL', 'Budget des vacances.xlsx', 'Train 84,00\nLocation 420,00\nTotal 504,00'],
  ['msedge', "Itinéraire jusqu'à la plage", '12 min à pied, 900 m'],
  ['explorer', 'Images', 'Accueil Bureau Téléchargements Images'],
];

const sampleRecords = (): LibraryRecord[] => {
  if (params.get('empty') === '1') return [];
  const now = Date.now();
  return Array.from({ length: 46 }, (_, index) => {
    const id = `sample-${index}`;
    const [appName, windowTitle, ocrText] = SAMPLES[index % SAMPLES.length];
    const { url, width, height } = IMAGES[index % IMAGES.length];
    const video = index % 9 === 4;
    return {
      id,
      filePath: video ? null : url,
      thumbPath: url,
      fileExists: !video,
      fileSize: 240_000 + index * 31_000,
      metadataJson: JSON.stringify({
        id,
        mode: index % 4 === 0 ? 'fullscreen' : 'area',
        mediaKind: video ? 'video' : 'image',
        mimeType: video ? 'video/mp4' : 'image/png',
        capturedAt: new Date(now - index * index * 2_400_000 - index * 600_000).toISOString(),
        width,
        height,
        displayWidth: 1920,
        displayHeight: 1080,
        scaleFactor: 1,
        durationMs: video ? 12_000 : undefined,
        appName,
        windowTitle,
        ocrText: video ? undefined : ocrText,
        ocrState: video ? undefined : 'done',
      }),
    };
  });
};

/** PNG of a sample, as the backend would read it from the library. */
const samplePng = async (id: unknown): Promise<string> => {
  const image = new Image();
  image.src = IMAGES[Number(String(id).split('-')[1]) % IMAGES.length].url;
  await image.decode();
  const canvas = document.createElement('canvas');
  canvas.width = image.naturalWidth;
  canvas.height = image.naturalHeight;
  canvas.getContext('2d')?.drawImage(image, 0, 0);
  return canvas.toDataURL('image/png').split(',')[1];
};

export const previewInvoke = async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
  const libraryDir = 'C:\\Users\\Camille\\Pictures\\Dendro Capture';
  switch (command) {
    case 'library_config':
      return { libraryDir, defaultLibraryDir: libraryDir, isCustom: false } as T;
    case 'library_list':
      return sampleRecords() as T;
    case 'library_read_image':
      return (await samplePng(args?.id)) as T;
    default:
      throw new Error('The desktop backend is not available in the browser preview');
  }
};
