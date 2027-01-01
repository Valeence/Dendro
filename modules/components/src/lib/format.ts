import type { Language } from '@dendro/lib/hub';
import type { Component, Found, Offer } from './components';

const UNITS = { fr: ['Go', 'To'], en: ['GB', 'TB'] };

const size = (value: number, step: number, language: Language) => {
  const big = value >= step;
  const amount = (big ? value / step : value).toLocaleString(language, { maximumFractionDigits: big ? 1 : value < 10 ? 1 : 0 });
  return `${amount} ${UNITS[language][big ? 1 : 0]}`;
};
/** Memory counts in 1024, as Windows and the makers do. */
export const memorySize = (bytes: number, language: Language) => size(bytes / 1024 ** 3, 1024, language);
/** Drives count in 1000, as written on their box. */
export const driveSize = (bytes: number, language: Language) => size(bytes / 1000 ** 3, 1000, language);

/** From `2026-11-03`. */
export const longDate = (date: string, language: Language) => {
  const time = Date.parse(date);
  if (Number.isNaN(time)) return '';
  return new Intl.DateTimeFormat(language, { dateStyle: 'long', timeZone: 'UTC' }).format(time);
};
/** From seconds since 1970. */
export const dayAndTime = (at: number, language: Language) =>
  new Intl.DateTimeFormat(language, { dateStyle: 'long', timeStyle: 'short' }).format(at * 1000);

export const gigahertz = (megahertz: number, language: Language) =>
  `${(megahertz / 1000).toLocaleString(language, { maximumFractionDigits: 1 })} GHz`;

/** Without the marks makers put in the middle of names. */
export const plain = (name: string) =>
  name
    .replace(/\((r|tm|c)\)|[®™]/gi, '')
    .replace(/\s+/g, ' ')
    .trim();

/** NVIDIA numbers its drivers by the last five digits of the version Windows shows. */
export const driverVersion = (version: string, maker: string) => {
  const digits = version.replace(/\D/g, '').slice(-5);
  const known = /nvidia/i.test(maker) && /^\d+\.\d+\.\d+\.\d{4}$/.test(version) && digits.length === 5;
  return known ? `${digits.slice(0, 3)}.${digits.slice(3)}` : version;
};

/** Whether an offer already gives a component what its maker has, or all there is when nobody else knows. */
export const isOffered = (component: Component, offer: Offer) =>
  component.place !== null &&
  offer.place === component.place &&
  (component.standing !== 'newer' || driverVersion(offer.to, offer.maker) === component.to);

/** Whether every component was compared, and nothing is left to do. */
export const isCurrent = ({ offers, components, missing }: Found) =>
  !offers.length && !missing.length && components.every(({ standing }) => standing === 'current' || standing === 'windows');
