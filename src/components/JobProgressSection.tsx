import { memo } from 'react'

import type { JobProgress, JobStatus } from '../types'
import { formatEta, formatNumber, formatPercent } from '../lib/format'
import { useI18n } from '../i18n'
import { useAppStore } from '../store/useAppStore'

interface JobProgressSectionProps {
  jobId: string
  fileName: string
  status: JobStatus
  fallback: JobProgress
}

const clampPercent = (value: number): number => Math.max(0, Math.min(100, value))

/**
 * Isolated progress slice subscriber: progress ticks update ONLY this tiny
 * component instead of re-rendering the entire QueueList or FileCard identity.
 */
export const JobProgressSection = memo(function JobProgressSection({
  jobId,
  fileName,
  status,
  fallback,
}: JobProgressSectionProps) {
  const { t, lang } = useI18n()
  const slice = useAppStore((s) => s.jobProgress[jobId]) ?? fallback
  const percentSuffix = lang === 'fa' || lang === 'ar' ? '٪' : '%'

  if (status !== 'processing' && status !== 'importing') {
    return null
  }

  const pct = slice.progress != null ? clampPercent(slice.progress) : null
  const isFinalizing = status === 'processing' && pct != null && pct >= 98
  const hasReliableEta =
    slice.etaSecs != null &&
    slice.etaSecs > 0 &&
    (pct == null || pct >= 2) &&
    !isFinalizing

  return (
    <>
      <div
        dir="ltr"
        role="progressbar"
        aria-label={fileName}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={pct != null ? Math.round(pct) : undefined}
        className="mt-2.5 h-1.5 overflow-hidden rounded-full bg-overlay/[0.06]"
      >
        {pct != null ? (
          <div
            className="h-full w-full origin-left rounded-full bg-gradient-to-r from-accent-400 to-emerald-400"
            style={{ transform: `scaleX(${pct / 100})` }}
          />
        ) : (
          <div className="h-full w-full overflow-hidden rounded-full">
            <div className="h-full w-1/3 animate-shimmer rounded-full bg-gradient-to-r from-accent-400/70 via-emerald-400/70 to-accent-400/70" />
          </div>
        )}
      </div>
      <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-zinc-500">
        {isFinalizing ? (
          <span className="text-accent-300">{t('status.finalizing')}</span>
        ) : hasReliableEta ? (
          <span>{t('card.eta', { time: formatEta(slice.etaSecs!, lang) })}</span>
        ) : status === 'processing' && pct != null && pct < 2 ? (
          <span>{t('card.calculatingEta')}</span>
        ) : null}
        {slice.fps != null && (
          <span>
            {t('card.processing', {
              fps: formatNumber(Math.round(slice.fps), lang),
              kbps: formatNumber(slice.kbps ?? 0, lang),
            })}
          </span>
        )}
        {pct != null && (
          <span className="font-medium text-zinc-400">
            {formatPercent(pct, lang)}
            {percentSuffix}
          </span>
        )}
      </div>
    </>
  )
})
