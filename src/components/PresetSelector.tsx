import { useState } from 'react'
import {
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
}

const PRESETS: PresetOption[] = [
  {
    id: 'telegram',
    icon: Send,
    titleKey: 'preset.telegram.title',
    subtitleKey: 'preset.telegram.subtitle',
  },
  {
    id: 'web',
    icon: Globe,
    titleKey: 'preset.web.title',
    subtitleKey: 'preset.web.subtitle',
  },
  {
    id: 'balanced',
    icon: Gauge,
    titleKey: 'preset.balanced.title',
    subtitleKey: 'preset.balanced.subtitle',
  },
  {
    id: 'high',
    icon: Sparkles,
    titleKey: 'preset.high.title',
    subtitleKey: 'preset.high.subtitle',
  },
  {
    id: 'extreme',
    icon: Archive,
    titleKey: 'preset.extreme.title',
    subtitleKey: 'preset.extreme.subtitle',
  },
  {
    id: 'lossless',
    icon: Shield,
    titleKey: 'preset.lossless.title',
    subtitleKey: 'preset.lossless.subtitle',
  },
]

type FormatCategory = 'video' | 'image' | 'audio'

const CATEGORY_FORMATS: Record<FormatCategory, string[]> = {
  video: VIDEO_EXTENSIONS,
  image: CONVERT_IMAGE_TARGETS,
  audio: AUDIO_EXTENSIONS,
}

export function PresetSelector() {
  const { t } = useI18n()
  const mode = useAppStore((s) => s.mode)
  const setMode = useAppStore((s) => s.setMode)
  const preset = useAppStore((s) => s.preset)
  const setPreset = useAppStore((s) => s.setPreset)
  const targetFormat = useAppStore((s) => s.targetFormat)
  const setTargetFormat = useAppStore((s) => s.setTargetFormat)
  const setReadyConfig = useAppStore((s) => s.setReadyConfig)

  const [category, setCategory] = useState<FormatCategory>('video')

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

  return (
    <section aria-label={t('mode.title')} className="flex flex-col gap-3">
      {/* Mode switch: Compress vs Convert */}
      <div
        role="group"
        aria-label={t('mode.title')}
        className="grid grid-cols-2 gap-1 rounded-2xl border border-overlay/[0.06] bg-ink-850 p-1"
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
                  className={`inline-flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-medium transition-colors ${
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
                  className={`inline-flex h-8 min-w-[3.2rem] items-center justify-center rounded-lg border px-2.5 font-mono text-xs font-semibold uppercase transition-colors ${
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

      {/* Presets grid (6 presets for both compression & conversion quality profile) */}
      <h2 className="text-sm font-medium text-zinc-400">{t('preset.title')}</h2>
      <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
        {PRESETS.map((option) => {
          const selected = preset === option.id
          const Icon = option.icon
          return (
            <button
              key={option.id}
              type="button"
              onClick={() => selectPreset(option.id)}
              aria-pressed={selected}
              className={`relative rounded-2xl border p-3.5 text-start transition-colors duration-150 ${
                selected
                  ? 'border-accent-400/60 bg-accent-400/10'
                  : 'border-overlay/[0.06] bg-ink-850 hover:border-overlay/15'
              }`}
            >
              {selected && (
                <span className="absolute end-2.5 top-2.5 flex h-4.5 w-4.5 items-center justify-center rounded-full bg-accent-400 text-zinc-950 p-0.5">
                  <Check className="h-3 w-3" strokeWidth={3} aria-hidden="true" />
                </span>
              )}
              <span className="flex items-center gap-2 pe-5">
                <Icon
                  className={`h-4 w-4 shrink-0 ${selected ? 'text-accent-300' : 'text-zinc-500'}`}
                  aria-hidden="true"
                />
                <span className="truncate text-sm font-medium text-zinc-100">
                  {t(option.titleKey)}
                </span>
              </span>
              <span className="mt-1 block text-[11px] leading-relaxed text-zinc-500">
                {t(option.subtitleKey)}
              </span>
            </button>
          )
        })}
      </div>
    </section>
  )
}
