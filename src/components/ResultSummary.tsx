import { memo } from 'react'
import { AlertTriangle, CheckCircle2, Plus } from 'lucide-react'

import type { Job } from '../types'
import { PICK_FILES_EVENT } from '../hooks/useHotkeys'
import { formatBytes, formatNumber, reductionPercent } from '../lib/format'
import { useI18n } from '../i18n'

interface ResultSummaryProps {
  jobs: Job[]
}

/**
 * Celebratory (or honest warning) summary card showing the concrete value
 * achieved across completed files: total bytes saved, % reduction, and quick
 * next steps.
 */
export const ResultSummary = memo(function ResultSummary({ jobs }: ResultSummaryProps) {
  const { t, lang } = useI18n()
  const doneJobs = jobs.filter((j) => j.status === 'done')
  if (doneJobs.length === 0) return null

  const withOutput = doneJobs.filter((j) => j.outputSize != null)
  const removedCount = doneJobs.length - withOutput.length
  const totalIn = withOutput.reduce((acc, j) => acc + j.inputSize, 0)
  const totalOut = withOutput.reduce((acc, j) => acc + (j.outputSize ?? 0), 0)
  const savedBytes = Math.max(0, totalIn - totalOut)
  const grew = withOutput.length > 0 && totalOut >= totalIn
  const pct = totalIn > 0 ? reductionPercent(totalIn, totalOut) : 0

  return (
    <div
      className={`mb-4 rounded-2xl border p-4 ${
        grew || (withOutput.length === 0 && removedCount > 0)
          ? 'border-amber-400/30 bg-amber-400/[0.06]'
          : 'border-emerald-400/25 bg-emerald-400/[0.06]'
      }`}
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 items-start gap-3">
          {grew || (withOutput.length === 0 && removedCount > 0) ? (
            <AlertTriangle
              className="mt-0.5 h-5 w-5 shrink-0 text-amber-300"
              aria-hidden="true"
            />
          ) : (
            <CheckCircle2
              className="mt-0.5 h-5 w-5 shrink-0 text-emerald-300"
              aria-hidden="true"
            />
          )}
          <div className="min-w-0">
            <p className="text-sm font-semibold text-zinc-100">
              {withOutput.length > 0 && !grew
                ? t('summary.title', {
                    count: formatNumber(withOutput.length, lang),
                    saved: formatBytes(savedBytes, lang),
                  })
                : grew
                  ? t('summary.grewTitle')
                  : t('summary.noSavingsTitle')}
            </p>
            <p className="mt-0.5 text-xs text-zinc-400">
              {withOutput.length > 0
                ? t('summary.detail', {
                    before: formatBytes(totalIn, lang),
                    after: formatBytes(totalOut, lang),
                    percent: formatNumber(Math.abs(pct), lang),
                  })
                : t('summary.removedDetail', {
                    count: formatNumber(removedCount, lang),
                  })}
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={() => window.dispatchEvent(new CustomEvent(PICK_FILES_EVENT))}
          className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-xl bg-overlay/10 px-3 text-xs font-medium text-zinc-100 transition-colors hover:bg-overlay/15"
        >
          <Plus className="h-3.5 w-3.5" aria-hidden="true" />
          {t('summary.compressMore')}
        </button>
      </div>
    </div>
  )
})
