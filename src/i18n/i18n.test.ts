import { describe, expect, it } from 'vitest'

import ar from './ar.json'
import de from './de.json'
import en from './en.json'
import es from './es.json'
import fa from './fa.json'
import fr from './fr.json'
import ru from './ru.json'
import tr from './tr.json'
import zh from './zh.json'
import { isRtlLang, SUPPORTED_LANGS, translate, type Lang } from './index'

const DICTS: Record<Lang, Record<string, string>> = {
  fa: fa as Record<string, string>,
  en: en as Record<string, string>,
  ar: ar as Record<string, string>,
  es: es as Record<string, string>,
  fr: fr as Record<string, string>,
  de: de as Record<string, string>,
  tr: tr as Record<string, string>,
  ru: ru as Record<string, string>,
  zh: zh as Record<string, string>,
}
const faDict = DICTS.fa
const enDict = DICTS.en
const arDict = DICTS.ar

describe('translation key parity', () => {
  it('has exactly the same keys in all supported languages', () => {
    const enKeys = Object.keys(enDict).sort()
    for (const lang of SUPPORTED_LANGS) {
      if (lang === 'en') continue
      const keys = Object.keys(DICTS[lang]).sort()
      const missing = enKeys.filter((k) => !keys.includes(k))
      const extra = keys.filter((k) => !enKeys.includes(k))
      expect(missing, `keys missing from ${lang}.json: ${missing.join(', ')}`).toEqual([])
      expect(extra, `extra keys in ${lang}.json: ${extra.join(', ')}`).toEqual([])
    }
  })

  it('maps every key to a non-empty string in all languages', () => {
    for (const lang of SUPPORTED_LANGS) {
      for (const [key, value] of Object.entries(DICTS[lang])) {
        expect(typeof value, `${lang}:${key}`).toBe('string')
        expect(value.trim().length, `${lang}:${key}`).toBeGreaterThan(0)
      }
    }
  })

  it('keeps the {placeholder} sets identical in all languages', () => {
    const placeholders = (value: string) => [...value.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort()
    for (const key of Object.keys(enDict)) {
      const enSet = placeholders(enDict[key])
      for (const lang of SUPPORTED_LANGS) {
        if (lang === 'en') continue
        expect(placeholders(DICTS[lang][key]), `${lang}:${key}`).toEqual(enSet)
      }
    }
  })

  it('defines every status and action key the UI references', () => {
    const required = [
      'status.queued',
      'status.probing',
      'status.processing',
      'status.done',
      'status.error',
      'status.canceled',
      'card.cancel',
      'card.retry',
      'card.remove',
      'queue.clear',
      'settings.language',
      'settings.languageHint',
      'error.unsupported_file',
      'error.file_not_found',
      'error.job_active',
      'error.ffmpeg_missing',
      'error.canceled',
      'error.encode_failed',
    ]
    for (const key of required) {
      for (const lang of SUPPORTED_LANGS) {
        expect(DICTS[lang][key], `${lang}.json missing ${key}`).toBeDefined()
      }
    }
  })

  it('classifies fa and ar as RTL and all others as LTR', () => {
    expect(isRtlLang('fa')).toBe(true)
    expect(isRtlLang('ar')).toBe(true)
    for (const lang of SUPPORTED_LANGS) {
      if (lang !== 'fa' && lang !== 'ar') {
        expect(isRtlLang(lang), lang).toBe(false)
      }
    }
  })
})

describe('translate', () => {
  it('resolves from the active dictionary', () => {
    expect(translate(faDict, enDict, 'status.done')).toBe('تمام شد')
    expect(translate(enDict, faDict, 'status.done')).toBe('Done')
    expect(translate(arDict, enDict, 'status.done')).toBe('اكتمل')
  })

  it('falls back to English and then to the raw key', () => {
    expect(translate({ some: 'مقدار' }, enDict, 'status.done')).toBe('Done')
    expect(translate({}, {}, 'missing.key')).toBe('missing.key')
  })

  it('interpolates {params}', () => {
    expect(translate(enDict, enDict, 'toast.enqueued', { count: 3 })).toBe(
      '3 file(s) added to the queue',
    )
    // Persian callers pass locale-formatted numbers (see formatNumber).
    expect(translate(faDict, faDict, 'toast.enqueued', { count: '۳' })).toBe(
      '۳ فایل به صف اضافه شد',
    )
  })
})
