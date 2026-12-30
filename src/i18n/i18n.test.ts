import { describe, expect, it } from 'vitest'

import ar from './ar.json'
import en from './en.json'
import fa from './fa.json'
import { isRtlLang, translate } from './index'

const faDict = fa as Record<string, string>
const enDict = en as Record<string, string>
const arDict = ar as Record<string, string>

describe('translation key parity', () => {
  it('has exactly the same keys in fa, en, and ar', () => {
    const faKeys = Object.keys(faDict).sort()
    const enKeys = Object.keys(enDict).sort()
    const arKeys = Object.keys(arDict).sort()
    const onlyFa = faKeys.filter((k) => !enKeys.includes(k))
    const onlyEn = enKeys.filter((k) => !faKeys.includes(k))
    const missingAr = enKeys.filter((k) => !arKeys.includes(k))
    const extraAr = arKeys.filter((k) => !enKeys.includes(k))
    expect(
      onlyFa,
      `keys missing from en.json: ${onlyFa.join(', ')}`,
    ).toEqual([])
    expect(
      onlyEn,
      `keys missing from fa.json: ${onlyEn.join(', ')}`,
    ).toEqual([])
    expect(
      missingAr,
      `keys missing from ar.json: ${missingAr.join(', ')}`,
    ).toEqual([])
    expect(
      extraAr,
      `extra keys in ar.json: ${extraAr.join(', ')}`,
    ).toEqual([])
  })

  it('maps every key to a non-empty string in all languages', () => {
    for (const [name, dict] of [
      ['fa', faDict],
      ['en', enDict],
      ['ar', arDict],
    ] as const) {
      for (const [key, value] of Object.entries(dict)) {
        expect(typeof value, `${name}:${key}`).toBe('string')
        expect(value.trim().length, `${name}:${key}`).toBeGreaterThan(0)
      }
    }
  })

  it('keeps the {placeholder} sets identical in all languages', () => {
    const placeholders = (value: string) => [...value.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort()
    for (const key of Object.keys(enDict)) {
      const enSet = placeholders(enDict[key])
      expect(placeholders(faDict[key]), `fa:${key}`).toEqual(enSet)
      expect(placeholders(arDict[key]), `ar:${key}`).toEqual(enSet)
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
      expect(faDict[key], `fa.json missing ${key}`).toBeDefined()
      expect(enDict[key], `en.json missing ${key}`).toBeDefined()
      expect(arDict[key], `ar.json missing ${key}`).toBeDefined()
    }
  })

  it('classifies fa and ar as RTL and en as LTR', () => {
    expect(isRtlLang('fa')).toBe(true)
    expect(isRtlLang('ar')).toBe(true)
    expect(isRtlLang('en')).toBe(false)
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
