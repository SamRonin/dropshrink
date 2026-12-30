import { ShieldCheck, Zap } from 'lucide-react'

import { formatNumber } from '../lib/format'
import { useI18n } from '../i18n'
import { useAppStore } from '../store/useAppStore'

export function Footer() {
  const { t, lang } = useI18n()
  const ffmpeg = useAppStore((s) => s.ffmpeg)
  const totalCount = useAppStore((s) => s.jobs.length)
  const doneCount = useAppStore((s) =>
    s.jobs.reduce((acc, j) => acc + (j.status === 'done' ? 1 : 0), 0),
  )

  const healthy = ffmpeg != null && ffmpeg.source !== 'none'

  const engineLabel =
    ffmpeg != null && ffmpeg.version != null && ffmpeg.source !== 'none'
      ? `FFmpeg ${ffmpeg.version} · ${t(`footer.source.${ffmpeg.source}`)}`
      : t('footer.missing')

  const hw = ffmpeg?.hwAccel
  const hwTitle = hw?.available ? hw.encoders.join(', ') : undefined

  return (
    <footer className="mt-auto flex min-h-11 shrink-0 items-center justify-between gap-3 border-t border-overlay/5 px-4 pb-[env(safe-area-inset-bottom)] text-xs text-zinc-500 sm:px-6">
      <div
        className="flex min-w-0 items-center gap-2"
        title={healthy ? undefined : t('footer.missingHint')}
      >
        <span
          aria-hidden="true"
          className={`h-2 w-2 shrink-0 rounded-full ${
            healthy ? 'bg-emerald-400 sm:animate-pulse' : 'bg-rose-400'
          }`}
        />
        <span className="truncate">
          {t('footer.engine')} · {engineLabel}
        </span>
        {hw?.available && (
          <span
            className="hidden shrink-0 items-center gap-1 rounded-full bg-accent-400/10 px-2 py-0.5 font-medium text-accent-300 sm:inline-flex"
            title={hwTitle}
          >
            <Zap className="h-3 w-3" aria-hidden="true" />
            {t('footer.hwChip')}
          </span>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-3">
        <span className="hidden sm:inline">
          {t('footer.jobs', {
            done: formatNumber(doneCount, lang),
            total: formatNumber(totalCount, lang),
          })}
        </span>
        <span className="inline-flex items-center gap-1.5 text-emerald-300/80">
          <ShieldCheck className="h-3.5 w-3.5" aria-hidden="true" />
          {t('header.offline')}
        </span>
      </div>
    </footer>
  )
}
