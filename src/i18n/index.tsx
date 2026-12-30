import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from 'react'

import fa from './fa.json'
import en from './en.json'
import ar from './ar.json'
import { api } from '../lib/tauri'

export type Lang = 'fa' | 'en' | 'ar'

export function isRtlLang(lang: Lang): boolean {
  return lang === 'fa' || lang === 'ar'
}

const LS_KEY = 'dropshrink.lang'

const dictionaries: Record<Lang, Record<string, string>> = {
  fa: fa as Record<string, string>,
  en: en as Record<string, string>,
  ar: ar as Record<string, string>,
}

interface I18nContextValue {
  lang: Lang
  dir: 'rtl' | 'ltr'
  t: (key: string, params?: Record<string, string | number>) => string
  setLang: (lang: Lang) => void
}

const I18nContext = createContext<I18nContextValue | null>(null)

/**
 * Pure lookup used by the context's `t` callback and by the unit tests:
 * resolves from the active language, falls back to English, then to the key
 * itself, and finally interpolates `{placeholder}` params.
 */
export function translate(
  dict: Record<string, string>,
  fallback: Record<string, string>,
  key: string,
  params?: Record<string, string | number>,
): string {
  let str = dict[key] ?? fallback[key] ?? key
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      str = str.replaceAll(`{${k}}`, String(v))
    }
  }
  return str
}

function detectInitialLang(): Lang {
  try {
    const saved = localStorage.getItem(LS_KEY)
    if (saved === 'fa' || saved === 'en' || saved === 'ar') return saved
  } catch {
    /* ignore */
  }
  const nav = typeof navigator !== 'undefined' ? navigator.language?.toLowerCase() ?? 'en' : 'en'
  if (nav.startsWith('fa')) return 'fa'
  if (nav.startsWith('ar')) return 'ar'
  return 'en'
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(detectInitialLang)

  const dir = isRtlLang(lang) ? 'rtl' : 'ltr'

  useEffect(() => {
    try {
      localStorage.setItem(LS_KEY, lang)
    } catch {
      /* ignore */
    }
    document.documentElement.lang = lang
    document.documentElement.dir = dir
    void api.setUiLang(lang).catch(() => undefined)
  }, [lang, dir])

  const setLang = useCallback((l: Lang) => setLangState(l), [])

  const t = useCallback(
    (key: string, params?: Record<string, string | number>) =>
      translate(dictionaries[lang], dictionaries.en, key, params),
    [lang],
  )

  const value = useMemo<I18nContextValue>(
    () => ({ lang, dir, t, setLang }),
    [lang, dir, t, setLang],
  )

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>
}

export function useI18n(): I18nContextValue {
  const ctx = useContext(I18nContext)
  if (!ctx) throw new Error('useI18n must be used inside <I18nProvider>')
  return ctx
}
