import { describe, expect, it } from 'vitest'

import en from './en.json'
import fa from './fa.json'
import { translate } from './index'

const faDict = fa as Record<string, string>
const enDict = en as Record<string, string>

describe('translation key parity', () => {
  it('has exactly the same keys in fa and en', () => {
    const faKeys = Object.keys(faDict).sort()
    const enKeys = Object.keys(enDict).sort()
    const onlyFa = faKeys.filter((k) => !enKeys.includes(k))
    const onlyEn = enKeys.filter((k) => !faKeys.includes(k))
    expect(
      onlyFa,
      `keys missing from en.json: ${onlyFa.join(', ')}`,
    ).toEqual([])
    expect(
      onlyEn,
      `keys missing from fa.json: ${onlyEn.join(', ')}`,
    ).toEqual([])
  })

  it('maps every key to a non-empty string in both languages', () => {
    for (const [key, value] of Object.entries(faDict)) {
      expect(typeof value, key).toBe('string')
      expect(value.trim().length, key).toBeGreaterThan(0)
    }
    for (const [key, value] of Object.entries(enDict)) {
      expect(typeof value, key).toBe('string')
      expect(value.trim().length, key).toBeGreaterThan(0)
    }
  })

  it('keeps the {placeholder} sets identical in both languages', () => {
    const placeholders = (value: string) => [...value.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort()
    for (const key of Object.keys(enDict)) {
      expect(placeholders(faDict[key]), key).toEqual(placeholders(enDict[key]))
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
    }
  })
})

describe('translate', () => {
  it('resolves from the active dictionary', () => {
    expect(translate(faDict, enDict, 'status.done')).toBe('تمام شد')
    expect(translate(enDict, faDict, 'status.done')).toBe('Done')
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
