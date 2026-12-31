// Sizes and dates, written the way each language does.
import type { Language } from '@dendro/lib/hub';

const LOCALE: Record<Language, string> = { fr: 'fr-FR', en: 'en-GB' };

/** `19,4 Mo` or `19.4 MB`. */
export const megabytes = (bytes: number, language: Language): string => {
  const size = bytes / 1_000_000;
  const figure = size.toLocaleString(LOCALE[language], { maximumFractionDigits: size < 100 ? 1 : 0 });
  return `${figure} ${language === 'fr' ? 'Mo' : 'MB'}`;
};

/** `18 h 12` and `aujourd’hui`, or `18:12` and `today`. */
export const moment = (time: number, language: Language) => {
  const date = new Date(time);
  const minutes = String(date.getMinutes()).padStart(2, '0');
  const today = date.toDateString() === new Date().toDateString();
  return {
    hour: `${date.getHours()}${language === 'fr' ? ' h ' : ':'}${minutes}`,
    day: today
      ? new Intl.RelativeTimeFormat(LOCALE[language], { numeric: 'auto' }).format(0, 'day')
      : date.toLocaleDateString(LOCALE[language], { day: 'numeric', month: 'long' }),
  };
};
