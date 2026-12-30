import { useCallback, useEffect, useRef, useState } from 'react'
import { ChevronDown, Lock, SlidersHorizontal, Unlock } from 'lucide-react'

import type { AppSettings, QualityMode } from '../types'
import { api } from '../lib/tauri'
import { formatNumber } from '../lib/format'
import { translateBackendError } from '../lib/jobActions'
import { useI18n } from '../i18n'
import { useAppStore } from '../store/useAppStore'

const QUALITY_MODES: QualityMode[] = ['preset', 'quality', 'targetsize']
const TARGET_CHIPS_MB = [5, 10, 25, 50]
const RESIZE_PRESETS: Array<{ label: string; w: number | null; h: number | null }> = [
  { label: '1080p', w: 1920, h: 1080 },
  { label: '720p', w: 1280, h: 720 },
  { label: '480p', w: 854, h: 480 },
]

function parseDimension(raw: string): number | null {
  const n = Number(raw)
  if (!raw.trim() || !Number.isFinite(n) || n <= 0) return null
  return Math.min(8192, Math.max(16, Math.round(n / 2) * 2))
}

function settingsEqual(a: AppSettings, b: AppSettings): boolean {
  return (
    a.qualityMode === b.qualityMode &&
    a.quality === b.quality &&
    a.targetSizeMb === b.targetSizeMb &&
    a.resizeWidth === b.resizeWidth &&
    a.resizeHeight === b.resizeHeight &&
    a.keepAspect === b.keepAspect
  )
}

/**
 * Advanced quality, target-size, and resize controls.
 * Keeps smooth local state while dragging sliders or typing numbers, and only
 * persists to the backend on release / debounce — eliminating redundant disk I/O.
 */
export function QualityResizePanel() {
  const { t, lang } = useI18n()
  const settings = useAppStore((s) => s.settings)
  const setSettings = useAppStore((s) => s.setSettings)
  const toast = useAppStore((s) => s.toast)

  const [open, setOpen] = useState(true)
  const [draftQuality, setDraftQuality] = useState<number>(settings?.quality ?? 70)
  const [draftTargetText, setDraftTargetText] = useState<string>(
    settings?.targetSizeMb != null ? String(settings.targetSizeMb) : '',
  )
  const [draftWidthText, setDraftWidthText] = useState<string>(
    settings?.resizeWidth != null ? String(settings.resizeWidth) : '',
  )
  const [draftHeightText, setDraftHeightText] = useState<string>(
    settings?.resizeHeight != null ? String(settings.resizeHeight) : '',
  )

  const debounceRef = useRef<number | null>(null)

  useEffect(() => {
    if (!settings) return
    setDraftQuality(settings.quality)
    setDraftTargetText(settings.targetSizeMb != null ? String(settings.targetSizeMb) : '')
    setDraftWidthText(settings.resizeWidth != null ? String(settings.resizeWidth) : '')
    setDraftHeightText(settings.resizeHeight != null ? String(settings.resizeHeight) : '')
  }, [
    settings?.quality,
    settings?.targetSizeMb,
    settings?.resizeWidth,
    settings?.resizeHeight,
  ])

  useEffect(() => {
    return () => {
      if (debounceRef.current !== null) {
        window.clearTimeout(debounceRef.current)
      }
    }
  }, [])

  const commitPatch = useCallback(
    (patch: Partial<AppSettings>) => {
      const current = useAppStore.getState().settings
      if (!current) return
      const next: AppSettings = { ...current, ...patch }
      if (settingsEqual(current, next)) return
      setSettings(next)
      api.updateSettings(next).catch((err: unknown) => {
        toast('error', translateBackendError(String(err), t))
      })
    },
    [setSettings, t, toast],
  )

  const scheduleCommit = useCallback(
    (patch: Partial<AppSettings>, delayMs = 400) => {
      if (debounceRef.current !== null) {
        window.clearTimeout(debounceRef.current)
      }
      debounceRef.current = window.setTimeout(() => {
        debounceRef.current = null
        commitPatch(patch)
      }, delayMs)
    },
    [commitPatch],
  )

  if (!settings) return null

  const flushQuality = (value: number) => {
    if (debounceRef.current !== null) {
      window.clearTimeout(debounceRef.current)
      debounceRef.current = null
    }
    commitPatch({ quality: value })
  }

  const qualitySummary =
    settings.qualityMode === 'quality'
      ? `${formatNumber(draftQuality, lang)}${lang === 'fa' || lang === 'ar' ? '٪' : '%'}`
      : settings.qualityMode === 'targetsize' && settings.targetSizeMb != null
        ? `${formatNumber(settings.targetSizeMb, lang)} MB`
        : t('advanced.mode.preset')

  const resizeSummary =
    settings.resizeWidth || settings.resizeHeight
      ? `${settings.resizeWidth ?? 'auto'}×${settings.resizeHeight ?? 'auto'}`
      : t('advanced.resizeOriginal')

  return (
    <section className="rounded-2xl border border-overlay/[0.06] bg-ink-850">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        className="flex w-full items-center justify-between gap-3 px-4 py-3 text-start transition-colors hover:bg-overlay/[0.02]"
      >
        <span className="flex min-w-0 items-center gap-2 text-xs font-medium text-zinc-300">
          <SlidersHorizontal className="h-3.5 w-3.5 shrink-0 text-accent-300" aria-hidden="true" />
          <span className="truncate">{t('advanced.title')}</span>
        </span>
        <span className="flex shrink-0 items-center gap-2">
          <span className="rounded-full bg-overlay/[0.05] px-2 py-0.5 text-[11px] text-zinc-400">
            {qualitySummary} · {resizeSummary}
          </span>
          <ChevronDown
            className={`h-4 w-4 text-zinc-500 transition-transform duration-150 ${
              open ? 'rotate-180' : ''
            }`}
            aria-hidden="true"
          />
        </span>
      </button>

      {open && (
        <div className="flex flex-col gap-4 border-t border-overlay/[0.05] px-4 py-4">
          {/* Quality & target size */}
          <div>
            <p className="text-xs font-medium text-zinc-300">{t('advanced.qualityMode')}</p>
            <div className="mt-2 grid grid-cols-3 gap-2">
              {QUALITY_MODES.map((mode) => {
                const selected = settings.qualityMode === mode
                return (
                  <button
                    key={mode}
                    type="button"
                    aria-pressed={selected}
                    onClick={() =>
                      commitPatch({
                        qualityMode: mode,
                        targetSizeMb:
                          mode === 'targetsize' ? (settings.targetSizeMb ?? 10) : settings.targetSizeMb,
                      })
                    }
                    className={`inline-flex h-10 items-center justify-center rounded-xl border px-2 text-xs font-medium transition-colors ${
                      selected
                        ? 'border-accent-400/60 bg-accent-400/10 text-accent-200'
                        : 'border-overlay/[0.06] bg-ink-900 text-zinc-400 hover:border-overlay/15 hover:text-zinc-200'
                    }`}
                  >
                    {t(`advanced.mode.${mode}`)}
                  </button>
                )
              })}
            </div>

            {settings.qualityMode === 'quality' && (
              <div className="mt-3">
                <div className="flex items-center justify-between text-xs text-zinc-400">
                  <span>{t('advanced.qualityValue', { value: formatNumber(draftQuality, lang) })}</span>
                </div>
                <input
                  type="range"
                  min={10}
                  max={100}
                  step={5}
                  value={draftQuality}
                  aria-label={t('advanced.qualityValue', { value: formatNumber(draftQuality, lang) })}
                  onChange={(e) => {
                    const next = Number(e.target.value)
                    setDraftQuality(next)
                    // Fallback debounce for non-pointer changes (e.g. keyboard hold).
                    scheduleCommit({ quality: next }, 450)
                  }}
                  onPointerUp={(e) => flushQuality(Number((e.target as HTMLInputElement).value))}
                  onTouchEnd={(e) => flushQuality(Number((e.target as HTMLInputElement).value))}
                  onKeyUp={(e) => flushQuality(Number((e.target as HTMLInputElement).value))}
                  onBlur={() => flushQuality(draftQuality)}
                  className="mt-2 w-full cursor-pointer accent-accent-500"
                />
                <p className="mt-1 text-[11px] text-zinc-500">{t('advanced.qualityHint')}</p>
              </div>
            )}

            {settings.qualityMode === 'targetsize' && (
              <div className="mt-3">
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    type="number"
                    min={0.5}
                    max={10000}
                    step={0.5}
                    dir="ltr"
                    value={draftTargetText}
                    onChange={(e) => {
                      const raw = e.target.value
                      setDraftTargetText(raw)
                      const val = Number(raw)
                      scheduleCommit({
                        targetSizeMb: raw.trim() && Number.isFinite(val) && val > 0 ? val : null,
                      })
                    }}
                    onBlur={() => {
                      const val = Number(draftTargetText)
                      commitPatch({
                        targetSizeMb:
                          draftTargetText.trim() && Number.isFinite(val) && val > 0 ? val : null,
                      })
                    }}
                    placeholder={t('advanced.targetSizeLabel')}
                    className="h-10 w-28 rounded-xl border border-overlay/[0.06] bg-ink-900 px-3 font-mono text-xs text-zinc-200 outline-none focus:border-accent-400/60"
                  />
                  {TARGET_CHIPS_MB.map((mb) => (
                    <button
                      key={mb}
                      type="button"
                      onClick={() => {
                        setDraftTargetText(String(mb))
                        commitPatch({ targetSizeMb: mb })
                      }}
                      className={`h-9 rounded-lg px-2.5 text-xs font-medium transition-colors ${
                        settings.targetSizeMb === mb
                          ? 'bg-accent-400/15 text-accent-300'
                          : 'bg-overlay/[0.04] text-zinc-400 hover:bg-overlay/10'
                      }`}
                    >
                      {formatNumber(mb, lang)} MB
                    </button>
                  ))}
                </div>
                <p className="mt-1.5 text-[11px] text-zinc-500">{t('advanced.targetSizeHint')}</p>
              </div>
            )}
          </div>

          {/* Custom resize dimensions */}
          <div>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-xs font-medium text-zinc-300">{t('advanced.resize')}</p>
              <button
                type="button"
                onClick={() => commitPatch({ keepAspect: !settings.keepAspect })}
                aria-pressed={settings.keepAspect}
                className={`inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium transition-colors ${
                  settings.keepAspect
                    ? 'bg-accent-400/10 text-accent-300'
                    : 'bg-overlay/[0.04] text-zinc-400'
                }`}
              >
                {settings.keepAspect ? (
                  <Lock className="h-3 w-3" aria-hidden="true" />
                ) : (
                  <Unlock className="h-3 w-3" aria-hidden="true" />
                )}
                {t('advanced.keepAspect')}
              </button>
            </div>

            <div className="mt-2 flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  setDraftWidthText('')
                  setDraftHeightText('')
                  commitPatch({ resizeWidth: null, resizeHeight: null })
                }}
                className={`h-9 rounded-lg px-2.5 text-xs font-medium transition-colors ${
                  !settings.resizeWidth && !settings.resizeHeight
                    ? 'bg-accent-400/15 text-accent-300'
                    : 'bg-overlay/[0.04] text-zinc-400 hover:bg-overlay/10'
                }`}
              >
                {t('advanced.resizeOriginal')}
              </button>
              {RESIZE_PRESETS.map((p) => {
                const active = settings.resizeWidth === p.w && settings.resizeHeight === p.h
                return (
                  <button
                    key={p.label}
                    type="button"
                    onClick={() => {
                      setDraftWidthText(p.w != null ? String(p.w) : '')
                      setDraftHeightText(p.h != null ? String(p.h) : '')
                      commitPatch({ resizeWidth: p.w, resizeHeight: p.h })
                    }}
                    className={`h-9 rounded-lg px-2.5 text-xs font-medium transition-colors ${
                      active
                        ? 'bg-accent-400/15 text-accent-300'
                        : 'bg-overlay/[0.04] text-zinc-400 hover:bg-overlay/10'
                    }`}
                  >
                    {p.label}
                  </button>
                )
              })}
            </div>

            <div className="mt-2.5 grid grid-cols-2 gap-2">
              <input
                type="number"
                min={16}
                max={8192}
                step={2}
                dir="ltr"
                value={draftWidthText}
                onChange={(e) => {
                  const raw = e.target.value
                  setDraftWidthText(raw)
                  scheduleCommit({ resizeWidth: parseDimension(raw) })
                }}
                onBlur={() => commitPatch({ resizeWidth: parseDimension(draftWidthText) })}
                placeholder={t('advanced.width')}
                aria-label={t('advanced.width')}
                className="h-10 rounded-xl border border-overlay/[0.06] bg-ink-900 px-3 font-mono text-xs text-zinc-200 outline-none focus:border-accent-400/60"
              />
              <input
                type="number"
                min={16}
                max={8192}
                step={2}
                dir="ltr"
                value={draftHeightText}
                onChange={(e) => {
                  const raw = e.target.value
                  setDraftHeightText(raw)
                  scheduleCommit({ resizeHeight: parseDimension(raw) })
                }}
                onBlur={() => commitPatch({ resizeHeight: parseDimension(draftHeightText) })}
                placeholder={t('advanced.height')}
                aria-label={t('advanced.height')}
                className="h-10 rounded-xl border border-overlay/[0.06] bg-ink-900 px-3 font-mono text-xs text-zinc-200 outline-none focus:border-accent-400/60"
              />
            </div>
            <p className="mt-1.5 text-[11px] text-zinc-500">{t('advanced.resizeHint')}</p>
          </div>
        </div>
      )}
    </section>
  )
}
