import React, { createContext, useContext, useMemo } from 'react';
import { en, type MessageKey, type Messages } from './locales/en';
import { fr } from './locales/fr';
import type { Language } from './types';

const MESSAGES: Record<Language, Messages> = { en, fr };

export type Translate = (key: MessageKey, vars?: Record<string, string | number>) => string;

/** Looks up a message and fills its `{name}` placeholders. Falls back to English, then to the key itself. */
export const translate = (language: Language, key: MessageKey, vars?: Record<string, string | number>): string => {
  const template = MESSAGES[language][key] ?? en[key] ?? key;
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) => (name in vars ? String(vars[name]) : match));
};

interface I18nValue {
  language: Language;
  t: Translate;
}

const I18nContext = createContext<I18nValue>({ language: 'fr', t: (key, vars) => translate('fr', key, vars) });

export const useI18n = (): I18nValue => useContext(I18nContext);

export const I18nProvider = ({ language, children }: { language: Language; children: React.ReactNode }) => {
  const value = useMemo<I18nValue>(() => ({ language, t: (key, vars) => translate(language, key, vars) }), [language]);
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
};

/** Locale used to format dates in the interface language. */
export const dateLocale = (language: Language): string => (language === 'fr' ? 'fr-FR' : 'en-GB');

/** Relative time ("5 min ago") for dates up to about a week old, then a short absolute date. */
export const relativeTime = (iso: string | undefined, language: Language): string => {
  if (!iso) return '';
  const time = new Date(iso).getTime();
  if (!Number.isFinite(time)) return '';
  const seconds = Math.max(0, Math.round((Date.now() - time) / 1000));
  const rtf = new Intl.RelativeTimeFormat(dateLocale(language), { numeric: 'auto', style: 'short' });
  if (seconds < 45) return rtf.format(0, 'second');
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return rtf.format(-minutes, 'minute');
  const hours = Math.round(minutes / 60);
  if (hours < 24) return rtf.format(-hours, 'hour');
  const days = Math.round(hours / 24);
  if (days < 8) return rtf.format(-days, 'day');
  return new Date(iso).toLocaleDateString(dateLocale(language), { day: 'numeric', month: 'short', year: 'numeric' });
};

export const fullDate = (iso: string, language: Language): string => {
  const date = new Date(iso);
  if (!Number.isFinite(date.getTime())) return '';
  return date.toLocaleString(dateLocale(language), {
    weekday: 'short',
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
};
