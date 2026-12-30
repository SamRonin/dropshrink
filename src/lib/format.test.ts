import { describe, expect, it } from 'vitest'

import {
  baseName,
  formatBytes,
  formatEta,
  formatNumber,
  formatPercent,
  reductionPercent,
} from './format'

describe('formatNumber', () => {
  it('uses Persian digits for fa, Arabic-Indic for ar, and Latin for en', () => {
    expect(formatNumber(1234, 'en')).toBe('1,234')
    expect(formatNumber(1234, 'fa')).toBe('۱٬۲۳۴')
    expect(formatNumber(1234, 'ar')).toBe('١٬٢٣٤')
  })
})

describe('formatBytes', () => {
  it('formats English units', () => {
    expect(formatBytes(500, 'en')).toBe('500 B')
    expect(formatBytes(1024, 'en')).toBe('1 KB')
    expect(formatBytes(1024 * 1024, 'en')).toBe('1 MB')
  })

  it('formats Persian and Arabic units', () => {
    expect(formatBytes(1024, 'fa')).toContain('کیلوبایت')
    expect(formatBytes(1024, 'ar')).toContain('كيلوبايت')
  })

  it('falls back to a dash for missing values', () => {
    expect(formatBytes(null, 'en')).toBe('—')
    expect(formatBytes(undefined, 'en')).toBe('—')
    expect(formatBytes(Number.NaN, 'en')).toBe('—')
  })
})

describe('formatEta', () => {
  it('renders zero-padded durations and the dash placeholder', () => {
    expect(formatEta(125, 'en')).toBe('02:05')
    expect(formatEta(3725, 'en')).toBe('01:02:05')
    expect(formatEta(null, 'en')).toBe('—')
    expect(formatEta(Number.NaN, 'en')).toBe('—')
  })

  it('renders Persian and Arabic-Indic digits', () => {
    expect(formatEta(125, 'fa')).toBe('۰۲:۰۵')
    expect(formatEta(125, 'ar')).toBe('٠٢:٠٥')
  })
})

describe('formatPercent', () => {
  it('clamps into 0..100', () => {
    expect(formatPercent(50.4, 'en')).toBe('50')
    expect(formatPercent(-5, 'en')).toBe('0')
    expect(formatPercent(150, 'en')).toBe('100')
  })
})

describe('reductionPercent', () => {
  it('computes the saved percentage and guards bad input', () => {
    expect(reductionPercent(1000, 500)).toBe(50)
    expect(reductionPercent(1000, 0)).toBe(100)
    expect(reductionPercent(1000, 1500)).toBe(0) // output bigger than input
    expect(reductionPercent(0, 500)).toBe(0)
  })
})

describe('baseName', () => {
  it('extracts the file name from both separators', () => {
    expect(baseName('/a/b/clip.mp4')).toBe('clip.mp4')
    expect(baseName('C:\\a\\b\\clip.mp4')).toBe('clip.mp4')
    expect(baseName('clip.mp4')).toBe('clip.mp4')
  })
})
