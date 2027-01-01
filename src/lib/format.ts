import type { Lang } from '../i18n'

function numberLocale(lang: Lang): string {
  switch (lang) {
    case 'fa':
      return 'fa-IR'
    case 'ar':
      return 'ar-EG'
    case 'es':
      return 'es-ES'
    case 'fr':
      return 'fr-FR'
    case 'de':
      return 'de-DE'
    case 'tr':
      return 'tr-TR'
    case 'ru':
      return 'ru-RU'
    case 'zh':
      return 'zh-CN'
    default:
      return 'en-US'
  }
}

/** Locale-aware number formatting (Persian digits for fa, Arabic-Indic for ar). */
export function formatNumber(value: number, lang: Lang): string {
  return value.toLocaleString(numberLocale(lang))
}

export function formatBytes(
  bytes: number | null | undefined,
  lang: Lang,
): string {
  if (bytes == null || Number.isNaN(bytes)) return '—'
  const units =
    lang === 'fa'
      ? ['بایت', 'کیلوبایت', 'مگابایت', 'گیگابایت']
      : lang === 'ar'
        ? ['بايت', 'كيلوبايت', 'ميجابايت', 'جيجابايت']
        : lang === 'ru'
          ? ['Б', 'КБ', 'МБ', 'ГБ']
          : lang === 'fr'
            ? ['o', 'Ko', 'Mo', 'Go']
            : ['B', 'KB', 'MB', 'GB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  const digits = value >= 100 || unit === 0 ? 0 : value >= 10 ? 1 : 2
  const formatted = value.toLocaleString(numberLocale(lang), {
    maximumFractionDigits: digits,
    minimumFractionDigits: 0,
  })
  return `${formatted} ${units[unit]}`
}

function twoDigits(n: number, lang: Lang): string {
  return formatNumber(Math.floor(n), lang).padStart(2, formatNumber(0, lang))
}

/** 125 → "2:05" (or Persian digits). Over an hour → "1:02:05". */
export function formatDuration(totalSeconds: number, lang: Lang): string {
  const secs = Math.max(0, Math.round(totalSeconds))
  const h = Math.floor(secs / 3600)
  const m = Math.floor((secs % 3600) / 60)
  const s = secs % 60
  if (h > 0) return `${twoDigits(h, lang)}:${twoDigits(m, lang)}:${twoDigits(s, lang)}`
  return `${twoDigits(m, lang)}:${twoDigits(s, lang)}`
}

export function formatEta(etaSecs: number | null, lang: Lang): string {
  if (etaSecs == null || !Number.isFinite(etaSecs)) return '—'
  return formatDuration(etaSecs, lang)
}

export function formatPercent(p: number, lang: Lang): string {
  const clamped = Math.max(0, Math.min(100, Math.round(p)))
  return formatNumber(clamped, lang)
}

/** Percentage of size saved, 0..100 (rounded). */
export function reductionPercent(input: number, output: number): number {
  if (!input || output == null || output >= input) return 0
  return Math.round(((input - output) / input) * 100)
}

/** Extract a human-safe file name from a full path (both separators). */
export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path
}
