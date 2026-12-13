import AsyncStorage from '@react-native-async-storage/async-storage';
import { getLocales } from 'expo-localization';
import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';

import { en, type Dictionary } from './en';
import { rw } from './rw';

export type Language = 'en' | 'rw';

const dictionaries: Record<Language, Dictionary> = { en, rw };
const STORAGE_KEY = 'elosung.language';

type I18n = {
  lang: Language;
  t: Dictionary;
  setLang: (lang: Language) => void;
};

const I18nContext = createContext<I18n | null>(null);

function deviceLanguage(): Language {
  return getLocales().some((l) => l.languageCode === 'rw') ? 'rw' : 'en';
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Language>(deviceLanguage);

  useEffect(() => {
    AsyncStorage.getItem(STORAGE_KEY).then((saved) => {
      if (saved === 'en' || saved === 'rw') setLangState(saved);
    });
  }, []);

  const setLang = useCallback((next: Language) => {
    setLangState(next);
    void AsyncStorage.setItem(STORAGE_KEY, next);
  }, []);

  const value = useMemo(() => ({ lang, t: dictionaries[lang], setLang }), [lang, setLang]);
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18n {
  const ctx = useContext(I18nContext);
  if (!ctx) throw new Error('useI18n outside I18nProvider');
  return ctx;
}

/** Replaces `{name}` placeholders. */
export function fill(template: string, values: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (_, k: string) => String(values[k] ?? `{${k}}`));
}
