import { useMemo, useState } from 'react'
import {
  AlertTriangle,
  Archive,
  Check,
  Film,
  Gauge,
  Globe,
  Image as ImageIcon,
  Minimize2,
  Music,
  Repeat,
  Send,
  Shield,
  SlidersHorizontal,
  Sparkles,
} from 'lucide-react'
import type { LucideIcon } from 'lucide-react'

import type { JobMode, Preset } from '../types'
import {
  AUDIO_EXTENSIONS,
  CONVERT_IMAGE_TARGETS,
  VIDEO_EXTENSIONS,
  api,
} from '../lib/tauri'
import { hapticTap } from '../lib/haptics'
import { useI18n } from '../i18n'
import { useAppStore } from '../store/useAppStore'

interface PresetOption {
  id: Preset
  icon: LucideIcon
  titleKey: string
  subtitleKey: string
  impactKey: string
  sizeLevel: 1 | 2 | 3
  qualityLevel: 1 | 2 | 3
}

/** 3 core everyday presets shown in Simple Mode (default). */
const SIMPLE_PRESETS: PresetOption[] = [
  {
    id: 'balanced',
    icon: Gauge,
    titleKey: 'preset.balanced.title',
    subtitleKey: 'preset.balanced.simpleSub',
    impactKey: 'preset.balanced.impact',
    sizeLevel: 2,
    qualityLevel: 2,
  },
  {
    id: 'extreme',
    icon: Archive,
    titleKey: 'preset.smaller.title',
    subtitleKey: 'preset.extreme.simpleSub',
    impactKey: 'preset.extreme.impact',
    sizeLevel: 1,
    qualityLevel: 1,
  },
  {
    id: 'high',
    icon: Sparkles,
    titleKey: 'preset.higher.title',
    subtitleKey: 'preset.high.simpleSub',
    impactKey: 'preset.high.impact',
    sizeLevel: 3,
    qualityLevel: 3,
  },
]

/** Specialized presets surfaced inside Advanced Mode so nothing is lost. */
const ADVANCED_PRESETS: PresetOption[] = [
  {
    id: 'telegram',
    icon: Send,
    titleKey: 'preset.telegram.title',
    subtitleKey: 'preset.telegram.subtitle',
    impactKey: 'preset.telegram.impact',
    sizeLevel: 1,
    qualityLevel: 2,
  },
  {
    id: 'web',
    icon: Globe,
    titleKey: 'preset.web.title',
    subtitleKey: 'preset.web.subtitle',
    impactKey: 'preset.web.impact',
    sizeLevel: 2,
    qualityLevel: 2,
  },
  {
    id: 'lossless',
    icon: Shield,
    titleKey: 'preset.lossless.title',
    subtitleKey: 'preset.lossless.subtitle',
    impactKey: 'preset.lossless.impact',
    sizeLevel: 3,
    qualityLevel: 3,
  },
]

type FormatCategory = 'video' | 'image' | 'audio'

const CATEGORY_FORMATS: Record<FormatCategory, string[]> = {
  video: VIDEO_EXTENSIONS,
  image: CONVERT_IMAGE_TARGETS,
  audio: AUDIO_EXTENSIONS,
}

function MeterDots({ level, tone }: { level: 1 | 2 | 3; tone: 'size' | 'quality' }) {
  const activeClass = tone === 'size' ? 'bg-accent-400' : 'bg-emerald-400'
  return (
    <span className="inline-flex items-center gap-0.5" aria-hidden="true">
      {[1, 2, 3].map((idx) => (
        <span
          key={idx}
          className={`h-1.5 w-1.5 rounded-full ${
            idx <= level ? activeClass : 'bg-overlay/15'
          }`}
        />
      ))}
    </span>
  )
}

export function PresetSelector() {
  const { t } = useI18n()
  const uiMode = useAppStore((s) => s.uiMode)
  const setUiMode = useAppStore((s) => s.setUiMode)
  const mode = useAppStore((s) => s.mode)
  const setMode = useAppStore((s) => s.setMode)
  const preset = useAppStore((s) => s.preset)
  const setPreset = useAppStore((s) => s.setPreset)
  const targetFormat = useAppStore((s) => s.targetFormat)
  const setTargetFormat = useAppStore((s) => s.setTargetFormat)
  const setReadyConfig = useAppStore((s) => s.setReadyConfig)
  const settings = useAppStore((s) => s.settings)
  const ffmpeg = useAppStore((s) => s.ffmpeg)
  const jobsKey = useAppStore((s) =>
    s.jobs.map((j) => `${j.kind}:${j.inputSize > 50 * 1024 * 1024 ? 'L' : 'S'}`).join(','),
  )

  const [category, setCategory] = useState<FormatCategory>('video')

  // Suggest the most sensible preset based on the user's selected files.
  const suggestion = useMemo<{ preset: Preset; reasonKey: string }>(() => {
    const entries = jobsKey ? jobsKey.split(',') : []
    const hasLargeVideo = entries.some((e) => e === 'video:L')
    if (hasLargeVideo) {
      return { preset: 'extreme', reasonKey: 'preset.suggest.largeVideo' }
    }
    return { preset: 'balanced', reasonKey: 'preset.suggest.balanced' }
  }, [jobsKey])

  // Inline caution when user selects heavy or potentially size-increasing options.
  const heavyWarning = useMemo<string | null>(() => {
    const hasVideo = jobsKey.includes('video:')
    if (preset === 'lossless' && hasVideo) {
      return t('preset.warn.losslessVideo')
    }
    if (settings?.webCodec === 'av1' && hasVideo && !ffmpeg?.hwAccel.encoders.some((e) => e.startsWith('av1_'))) {
      return t('preset.warn.av1Software')
    }
    if (settings?.qualityMode === 'quality' && settings.quality >= 92) {
      return t('preset.warn.highQuality')
    }
    return null
  }, [ffmpeg, jobsKey, preset, settings, t])

  const syncConfig = (nextPreset: Preset, nextMode: JobMode, nextFormat: string) => {
    setReadyConfig(nextPreset, nextMode, nextMode === 'convert' ? nextFormat : null)
    api
      .setReadyConfig(nextPreset, nextMode, nextMode === 'convert' ? nextFormat : null)
      .catch(() => undefined)
  }

  const selectMode = (nextMode: JobMode) => {
    hapticTap()
    setMode(nextMode)
    syncConfig(preset, nextMode, targetFormat)
  }

  const selectPreset = (id: Preset) => {
    hapticTap()
    setPreset(id)
    syncConfig(id, mode, targetFormat)
  }

  const selectFormat = (fmt: string) => {
    hapticTap()
    setTargetFormat(fmt)
    syncConfig(preset, 'convert', fmt)
  }

  const switchCategory = (cat: FormatCategory) => {
    hapticTap()
    setCategory(cat)
    const first = CATEGORY_FORMATS[cat][0]
    if (first && !CATEGORY_FORMATS[cat].includes(targetFormat)) {
      selectFormat(first)
    }
  }

  const renderPresetCard = (option: PresetOption) => {
    const selected = preset === option.id
    const recommended = suggestion.preset === option.id
    const Icon = option.icon
    return (
      <button
        key={option.id}
        type="button"
        onClick={() => selectPreset(option.id)}
        aria-pressed={selected}
        className={`relative flex flex-col justify-between rounded-2xl border p-3.5 text-start transition-colors duration-150 ${
          selected
            ? 'border-accent-400/60 bg-accent-400/10'
            : 'border-overlay/[0.06] bg-ink-850 hover:border-overlay/15'
        }`}
      >
        <div>
          {selected && (
            <span className="absolute end-2.5 top-2.5 flex h-5 w-5 items-center justify-center rounded-full bg-accent-400 p-0.5 text-zinc-950">
              <Check className="h-3 w-3" strokeWidth={3} aria-hidden="true" />
            </span>
          )}
          <span className="flex items-center gap-2 pe-6">
            <Icon
              className={`h-4 w-4 shrink-0 ${selected ? 'text-accent-300' : 'text-zinc-500'}`}
              aria-hidden="true"
            />
            <span className="truncate text-sm font-medium text-zinc-100">
              {t(option.titleKey)}
            </span>
          </span>
          <span className="mt-1 block text-[11px] leading-relaxed text-zinc-400">
            {t(option.subtitleKey)}
          </span>
        </div>
        <div className="mt-2.5 flex flex-wrap items-center justify-between gap-1.5 border-t border-overlay/[0.04] pt-2 text-[10px]">
          <span className="rounded-full bg-overlay/[0.05] px-2 py-0.5 font-medium text-zinc-300">
            {t(option.impactKey)}
          </span>
          <span className="flex items-center gap-2 text-zinc-500">
            <span className="inline-flex items-center gap-1" title={t('preset.meter.quality')}>
              <MeterDots level={option.qualityLevel} tone="quality" />
            </span>
            {recommended && (
              <span className="rounded-full bg-emerald-400/15 px-1.5 py-0.5 font-semibold text-emerald-300">
                {t('preset.recommended')}
              </span>
            )}
          </span>
        </div>
      </button>
    )
  }

  return (
    <section aria-label={t('mode.title')} className="flex flex-col gap-3">
      {/* Top row: Mode switch + Simple / Advanced switch */}
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        <div
          role="group"
          aria-label={t('mode.title')}
          className="grid flex-1 grid-cols-2 gap-1 rounded-2xl border border-overlay/[0.06] bg-ink-850 p-1"
        >
          <button
            type="button"
            onClick={() => selectMode('compress')}
            aria-pressed={mode === 'compress'}
            className={`inline-flex h-10 items-center justify-center gap-2 rounded-xl text-xs font-semibold transition-colors ${
              mode === 'compress'
                ? 'bg-accent-500/15 text-accent-300'
                : 'text-zinc-400 hover:text-zinc-200'
            }`}
          >
            <Minimize2 className="h-4 w-4" aria-hidden="true" />
            {t('mode.compress')}
          </button>
          <button
            type="button"
            onClick={() => selectMode('convert')}
            aria-pressed={mode === 'convert'}
            className={`inline-flex h-10 items-center justify-center gap-2 rounded-xl text-xs font-semibold transition-colors ${
              mode === 'convert'
                ? 'bg-accent-500/15 text-accent-300'
                : 'text-zinc-400 hover:text-zinc-200'
            }`}
          >
            <Repeat className="h-4 w-4" aria-hidden="true" />
            {t('mode.convert')}
          </button>
        </div>

        <button
          type="button"
          onClick={() => {
            hapticTap()
            setUiMode(uiMode === 'simple' ? 'advanced' : 'simple')
          }}
          aria-pressed={uiMode === 'advanced'}
          className={`inline-flex h-10 shrink-0 items-center justify-center gap-1.5 rounded-2xl border px-3.5 text-xs font-medium transition-colors ${
            uiMode === 'advanced'
              ? 'border-accent-400/50 bg-accent-400/10 text-accent-200'
              : 'border-overlay/[0.06] bg-ink-850 text-zinc-400 hover:text-zinc-200'
          }`}
        >
          <SlidersHorizontal className="h-3.5 w-3.5" aria-hidden="true" />
          {uiMode === 'advanced' ? t('uiMode.advanced') : t('uiMode.simple')}
        </button>
      </div>

      {/* Convert format picker */}
      {mode === 'convert' && (
        <div className="rounded-2xl border border-overlay/[0.06] bg-ink-850 p-3.5 sm:p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs font-medium text-zinc-300">{t('convert.targetFormat')}</p>
            <div className="flex items-center gap-1 rounded-xl bg-ink-900 p-1">
              {(
                [
                  ['video', Film, 'convert.cat.video'],
                  ['image', ImageIcon, 'convert.cat.image'],
                  ['audio', Music, 'convert.cat.audio'],
                ] as const
              ).map(([cat, Icon, key]) => (
                <button
                  key={cat}
                  type="button"
                  onClick={() => switchCategory(cat)}
                  aria-pressed={category === cat}
                  className={`inline-flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-medium transition-colors ${
                    category === cat
                      ? 'bg-accent-500/15 text-accent-300'
                      : 'text-zinc-400 hover:text-zinc-200'
                  }`}
                >
                  <Icon className="h-3 w-3" aria-hidden="true" />
                  {t(key)}
                </button>
              ))}
            </div>
          </div>
          <div className="mt-3 flex flex-wrap gap-1.5" dir="ltr">
            {CATEGORY_FORMATS[category].map((fmt) => {
              const selected = targetFormat === fmt
              return (
                <button
                  key={fmt}
                  type="button"
                  aria-pressed={selected}
                  onClick={() => selectFormat(fmt)}
                  className={`inline-flex h-9 min-w-[3.2rem] items-center justify-center rounded-lg border px-2.5 font-mono text-xs font-semibold uppercase transition-colors ${
                    selected
                      ? 'border-accent-400/60 bg-accent-400/15 text-accent-200'
                      : 'border-overlay/[0.06] bg-ink-900 text-zinc-400 hover:border-overlay/15 hover:text-zinc-200'
                  }`}
                >
                  {fmt}
                </button>
              )
            })}
          </div>
          <p className="mt-2.5 text-[11px] text-zinc-500">{t('convert.hint')}</p>
        </div>
      )}

      {/* Simple Mode: 3 clean choices with plain-language size/quality comparison */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-xs font-medium text-zinc-400">{t('preset.title')}</h2>
        <span className="text-[11px] text-zinc-500">{t(suggestion.reasonKey)}</span>
      </div>
      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
        {SIMPLE_PRESETS.map(renderPresetCard)}
      </div>

      {/* Advanced Mode reveals specialized presets (Telegram / Web / Lossless) */}
      {uiMode === 'advanced' && (
        <div className="flex flex-col gap-2">
          <p className="text-[11px] font-medium text-zinc-500">{t('preset.specializedTitle')}</p>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            {ADVANCED_PRESETS.map(renderPresetCard)}
          </div>
        </div>
      )}

      {heavyWarning && (
        <div className="flex items-start gap-2 rounded-xl bg-amber-400/[0.07] px-3 py-2 text-xs text-amber-300/90">
          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span>{heavyWarning}</span>
        </div>
      )}
    </section>
  )
}
