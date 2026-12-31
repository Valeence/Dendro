// Numbers, dates and addresses, as people write them.
import type { Entry } from './remote';

type Language = 'fr' | 'en';

const locale = (language: Language) => (language === 'fr' ? 'fr-FR' : 'en-GB');

/** In thousands, as macOS counts a file or a disk. */
export const bytes = (value: number, language: Language): string => scaled(value, 1000, language);
/** In 1024s, as macOS counts memory. */
export const memory = (value: number, language: Language): string => scaled(value, 1024, language);

const scaled = (value: number, step: number, language: Language) => {
  const units = language === 'fr' ? ['o', 'Ko', 'Mo', 'Go', 'To'] : ['B', 'KB', 'MB', 'GB', 'TB'];
  let unit = 0;
  let left = value;
  while (left >= step && unit < units.length - 1) {
    left /= step;
    unit += 1;
  }
  const digits = unit < 2 || left >= 100 ? 0 : 1;
  return `${left.toLocaleString(locale(language), { maximumFractionDigits: digits })} ${units[unit]}`;
};

/** `3 j 4 h`, `4 h 12 min` or `12 min`. */
export const lasting = (seconds: number, language: Language): string => {
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);
  const day = language === 'fr' ? 'j' : 'd';
  if (days) return `${days} ${day} ${hours % 24} h`;
  if (hours) return `${hours} h ${minutes % 60} min`;
  return `${Math.max(1, minutes)} min`;
};

export const date = (seconds: number, language: Language): string => {
  // The Mac can say anything, and an impossible date would stop the page.
  const when = new Date(seconds * 1000);
  return Number.isNaN(when.getTime())
    ? ''
    : when.toLocaleDateString(locale(language), { day: 'numeric', month: 'short', year: 'numeric' });
};

export const percent = (value: number, language: Language): string =>
  `${Math.round(value)}${language === 'fr' ? ' ' : ''}%`;

/** `marie@192.168.1.20` pasted in either field fills both. */
export const splitAccount = (text: string): { user: string; address: string } | null => {
  const [, user, address] = /^\s*(?:ssh\s+)?([^\s@]+)@([^\s@]+)\s*$/.exec(text) ?? [];
  return user && address ? { user, address } : null;
};

/** The folders that lead to `path`, from the one of the user when it is inside. */
export const trail = (path: string, home: string): Array<{ name: string; path: string }> => {
  const inside = path === home || path.startsWith(`${home}/`);
  const steps = [{ name: inside ? '~' : '/', path: inside ? home : '/' }];
  let at = inside ? home : '';
  for (const name of path.slice(at.length).split('/').filter(Boolean)) {
    at += `/${name}`;
    steps.push({ name, path: at });
  }
  return steps;
};

export const join = (folder: string, name: string): string => `${folder.replace(/\/+$/, '')}/${name}`;

/** Folders first, then as macOS sorts names. */
export const sorted = (entries: Entry[], language: Language): Entry[] => {
  const { compare } = new Intl.Collator(language, { numeric: true, sensitivity: 'base' });
  return [...entries].sort((a, b) => Number(b.folder) - Number(a.folder) || compare(a.name, b.name));
};
