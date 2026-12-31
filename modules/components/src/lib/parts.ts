// What the page says about each part of the PC.
import type { Language } from '@dendro/lib/hub';
import type { Card, Hardware } from './components';
import { driveSize, driverVersion, gigahertz, longDate, memorySize, plain } from './format';
import { makers, type Texts } from './texts';

export const PARTS = ['processor', 'graphics', 'board', 'memory', 'drives', 'screens', 'network', 'sound'] as const;
export type PartId = (typeof PARTS)[number];

export interface Group {
  title: string;
  /** What is said, and its value. */
  rows: [string, string][];
  support: string | null;
}

export interface Part {
  /** In the column on the left, and in the summary. Empty when nothing is known. */
  short: string;
  title: string;
  /** Whether the rows are things of their own rather than facts about the title. */
  list: boolean;
  groups: Group[];
}

const line = (...parts: string[]) => parts.filter(Boolean).join(' · ');
const known = (rows: [string, string][]) => rows.filter(([, value]) => value);
const list = (title: string, names: string[], rows: [string, string][]): Part => ({
  short: names.join(', '),
  title,
  list: true,
  groups: [{ title: '', rows, support: null }],
});

export const describe = (id: PartId, pc: Hardware, t: Texts, language: Language): Part => {
  const title = t.parts[id];
  const drivers = (cards: Card[]) =>
    list(
      title,
      cards.map((card) => plain(card.name)),
      cards.map((card) => [plain(card.name), line(driverVersion(card.version, card.provider), longDate(card.date, language))]),
    );
  switch (id) {
    case 'processor': {
      const { name, cores, threads, megahertz } = pc.processor;
      const rows = known([
        [t.cores, cores ? String(cores) : ''],
        [t.threads, threads ? String(threads) : ''],
        [t.speed, megahertz ? gigahertz(megahertz, language) : ''],
      ]);
      return { short: name, title: name || title, list: false, groups: [{ title: '', rows, support: null }] };
    }
    case 'graphics': {
      const names = pc.graphics.map((card) => plain(card.name));
      return {
        short: names.join(', '),
        title: names.length === 1 ? names[0] : title,
        list: false,
        groups: pc.graphics.map((card, index) => ({
          title: names.length === 1 ? '' : names[index],
          rows: known([
            [t.ownMemory, card.memory ? memorySize(card.memory, language) : ''],
            [t.driver, driverVersion(card.version, card.provider)],
            [t.driverDate, longDate(card.date, language)],
          ]),
          support: card.support,
        })),
      };
    }
    case 'board': {
      const { maker, model, system, bios, biosDate, support } = pc.board;
      const name = [support ? makers[support] : maker, model].filter(Boolean).join(' ');
      const rows = known([
        [t.pc, system],
        [t.bios, bios],
        [t.biosDate, longDate(biosDate, language)],
      ]);
      return { short: name, title: name || title, list: false, groups: [{ title: '', rows, support }] };
    }
    case 'memory': {
      const { total, modules, slots } = pc.memory;
      const short = total ? [memorySize(total, language), modules[0]?.kind].filter(Boolean).join(' ') : '';
      const rows = modules.map((module, index): [string, string] => [
        line(t.module(index + 1), [module.maker, module.part].filter(Boolean).join(' ')),
        line(memorySize(module.size, language), module.speed ? `${module.speed} MT/s` : ''),
      ]);
      if (slots) rows.push([t.slots, t.slotsUsed(modules.length, slots)]);
      return { short, title: short || title, list: true, groups: [{ title: '', rows, support: null }] };
    }
    case 'drives':
      return list(
        title,
        pc.drives.map((drive) => `${drive.name || t.unnamed} (${driveSize(drive.size, language)})`),
        pc.drives.map((drive) => [drive.name || t.unnamed, line(driveSize(drive.size, language), t.drives[drive.kind])]),
      );
    case 'screens':
      return list(
        title,
        pc.screens.map((screen) => screen.name || t.builtIn),
        pc.screens.map((screen) => [
          screen.name || t.builtIn,
          line(`${screen.width} × ${screen.height}`, screen.refresh ? `${screen.refresh} Hz` : ''),
        ]),
      );
    case 'network':
      return drivers(pc.network);
    case 'sound':
      return drivers(pc.sound);
  }
};

/** Everything, as text to send to someone. */
export const summary = (pc: Hardware, t: Texts, language: Language) =>
  PARTS.flatMap((id) => {
    const part = describe(id, pc, t, language);
    if (!part.short) return [];
    const groups = part.groups.flatMap(({ title, rows }) => [
      ...(title ? [`  ${title}`] : []),
      ...rows.map(([label, value]) => `  ${title ? '  ' : ''}${label}${value ? t.colon + value : ''}`),
    ]);
    return [part.title === t.parts[id] ? part.title : `${t.parts[id]}${t.colon}${part.title}`, ...groups];
  }).join('\n');
