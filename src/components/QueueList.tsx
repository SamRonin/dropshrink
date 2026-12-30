import { memo, useEffect, useMemo, useRef, useState } from 'react'
import { AnimatePresence } from 'framer-motion'
import {
  AlertTriangle,
  FolderOpen,
  Pause,
  Play,
  RotateCcw,
  Trash2,
} from 'lucide-react'

import { FileCard } from './FileCard'
import { ResultSummary } from './ResultSummary'
import {
  api,
  formatOutputDirLabel,
  startAndroidServiceIfAvailable,
} from '../lib/tauri'
import { hapticTap } from '../lib/haptics'
import { translateBackendError } from '../lib/jobActions'
import { formatNumber } from '../lib/format'
import { useI18n } from '../i18n'
import {
  activeJobCount,
  finishedJobCount,
  startableJobCount,
  useAppStore,
} from '../store/useAppStore'

const VIRTUAL_THRESHOLD = 20
const ESTIMATED_CARD_HEIGHT = 176
const OVERSCAN = 5

const FileCardRow = memo(function FileCardRow({ id }: { id: string }) {
  const job = useAppStore((s) => s.jobs.find((j) => j.id === id))
  if (!job) return null
  return <FileCard job={job} />
})

export function QueueList() {
  const { t, lang } = useI18n()
  // Subscribe to a primitive id string so progress updates NEVER re-render QueueList.
  const idKey = useAppStore((s) => s.jobs.map((j) => j.id).join('\0'))
  const jobs = useAppStore((s) => s.jobs)
  const mode = useAppStore((s) => s.mode)
  const queuePaused = useAppStore((s) => s.queuePaused)
  const setQueuePaused = useAppStore((s) => s.setQueuePaused)
  const resourcePolicy = useAppStore((s) => s.resourcePolicy)
  const recoveryJobs = useAppStore((s) => s.recoveryJobs)
  const setRecoveryJobs = useAppStore((s) => s.setRecoveryJobs)
  const addJobs = useAppStore((s) => s.addJobs)
  const autoSave = useAppStore((s) => s.settings?.autoSave ?? true)
  const outputDir = useAppStore((s) => s.settings?.outputDir ?? null)
  const defaultOutputDir = useAppStore((s) => s.defaultOutputDir)
  const setSettingsOpen = useAppStore((s) => s.setSettingsOpen)
  const clearFinished = useAppStore((s) => s.clearFinished)
  const toast = useAppStore((s) => s.toast)

  const jobIds = useMemo(() => (idKey ? idKey.split('\0') : []), [idKey])
  const finished = finishedJobCount(jobs)
  const startable = startableJobCount(jobs)
  const active = activeJobCount(jobs)

  // Lightweight window virtualization for queues with > 20 items.
  const listRef = useRef<HTMLUListElement>(null)
  const [windowRange, setWindowRange] = useState<{ start: number; end: number }>({
    start: 0,
    end: VIRTUAL_THRESHOLD + OVERSCAN,
  })
  const shouldVirtualize = jobIds.length > VIRTUAL_THRESHOLD

  useEffect(() => {
    if (!shouldVirtualize) return
    const scroller = document.querySelector('main')
    if (!scroller) return
    const updateRange = () => {
      const listTop = listRef.current?.offsetTop ?? 0
      const relScroll = Math.max(0, scroller.scrollTop - listTop)
      const viewH = scroller.clientHeight || 720
      const start = Math.max(0, Math.floor(relScroll / ESTIMATED_CARD_HEIGHT) - OVERSCAN)
      const end = Math.min(
        jobIds.length,
        Math.ceil((relScroll + viewH) / ESTIMATED_CARD_HEIGHT) + OVERSCAN,
      )
      setWindowRange((prev) =>
        prev.start === start && prev.end === end ? prev : { start, end },
      )
    }
    updateRange()
    scroller.addEventListener('scroll', updateRange, { passive: true })
    window.addEventListener('resize', updateRange)
    return () => {
      scroller.removeEventListener('scroll', updateRange)
      window.removeEventListener('resize', updateRange)
    }
  }, [jobIds.length, shouldVirtualize])

  const onStartAll = () => {
    const readyIds = jobs
      .filter((j) => j.status === 'ready' || j.status === 'importing')
      .map((j) => j.id)
    if (readyIds.length === 0) return
    hapticTap()
    startAndroidServiceIfAvailable()
    api
      .startJobs(readyIds)
      .then(() => toast('success', t('toast.started')))
      .catch((err: unknown) => toast('error', translateBackendError(String(err), t)))
  }

  const onTogglePause = () => {
    hapticTap()
    const next = !queuePaused
    setQueuePaused(next)
    api.setQueuePaused(next).catch(() => setQueuePaused(!next))
  }

  const onClearFinished = () => {
    api
      .clearFinishedJobs()
      .then(() => clearFinished())
      .catch((err: unknown) => toast('error', String(err)))
  }

  const onRecover = () => {
    const paths = recoveryJobs.map((r) => r.inputPath)
    if (paths.length === 0) return
    const first = recoveryJobs[0]
    api
      .enqueueFiles(paths, first.preset, first.mode, first.targetFormat)
      .then((newJobs) => {
        addJobs(newJobs)
        setRecoveryJobs([])
        toast(
          'success',
          t('toast.enqueued', { count: formatNumber(newJobs.length, lang) }),
        )
      })
      .catch((err: unknown) => {
        setRecoveryJobs([])
        toast('error', translateBackendError(String(err), t))
      })
  }

  if (jobIds.length === 0 && recoveryJobs.length === 0) return null

  const ctaLabel =
    mode === 'convert'
      ? t('cta.convertFiles', { count: formatNumber(startable, lang) })
      : t('cta.compressFiles', { count: formatNumber(startable, lang) })

  const destinationLabel = autoSave
    ? outputDir
      ? formatOutputDirLabel(outputDir)
      : (defaultOutputDir ?? t('settings.outputDirAuto'))
    : t('output.manualCacheNote')

  const visibleIds = shouldVirtualize
    ? jobIds.slice(windowRange.start, windowRange.end)
    : jobIds
  const topPad = shouldVirtualize ? windowRange.start * ESTIMATED_CARD_HEIGHT : 0
  const bottomPad = shouldVirtualize
    ? Math.max(0, (jobIds.length - windowRange.end) * ESTIMATED_CARD_HEIGHT)
    : 0

  return (
    <section aria-label={t('queue.title')} className={startable > 0 ? 'pb-20 sm:pb-0' : ''}>
      {/* Recovery prompt after Android process kill */}
      {recoveryJobs.length > 0 && (
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-accent-400/30 bg-accent-400/[0.07] px-3.5 py-2.5 text-xs">
          <span className="text-zinc-200">
            {t('recovery.banner', { count: formatNumber(recoveryJobs.length, lang) })}
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setRecoveryJobs([])}
              className="rounded-lg px-2 py-1 text-zinc-400 hover:text-zinc-200"
            >
              {t('recovery.dismiss')}
            </button>
            <button
              type="button"
              onClick={onRecover}
              className="inline-flex h-8 items-center gap-1 rounded-lg bg-accent-500 px-3 font-semibold text-zinc-950"
            >
              <RotateCcw className="h-3 w-3" aria-hidden="true" />
              {t('recovery.restore')}
            </button>
          </div>
        </div>
      )}

      {/* Thermal / low-RAM slowdown transparency notice */}
      {resourcePolicy && resourcePolicy.throttleLevel !== 'none' && (
        <div className="mb-3 flex items-start gap-2 rounded-xl bg-amber-400/[0.07] px-3 py-2 text-xs text-amber-300/90">
          <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span>{t('resource.throttled')}</span>
        </div>
      )}

      {/* Transparent output destination bar */}
      {jobIds.length > 0 && (
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-overlay/[0.05] bg-ink-900/70 px-3 py-2 text-xs">
          <span className="flex min-w-0 items-center gap-1.5 text-zinc-400">
            <FolderOpen className="h-3.5 w-3.5 shrink-0 text-accent-300" aria-hidden="true" />
            <span className="shrink-0">{t('output.savesTo')}:</span>
            <span dir="ltr" className="truncate font-mono text-[11px] text-zinc-200">
              {destinationLabel}
            </span>
          </span>
          <button
            type="button"
            onClick={() => setSettingsOpen(true)}
            className="shrink-0 font-medium text-accent-300 hover:text-accent-200"
          >
            {t('output.change')}
          </button>
        </div>
      )}

      {/* Celebratory / cautionary result summary */}
      <ResultSummary jobs={jobs} />

      {/* Queue toolbar */}
      {jobIds.length > 0 && (
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <h2 className="text-sm font-medium text-zinc-400">{t('queue.title')}</h2>
            <span className="rounded-full bg-overlay/5 px-2.5 py-0.5 text-xs text-zinc-400">
              {t('queue.count', { count: formatNumber(jobIds.length, lang) })}
            </span>
          </div>
          <div className="flex items-center gap-2">
            {active > 0 && (
              <button
                type="button"
                onClick={onTogglePause}
                className="inline-flex h-9 items-center gap-1.5 rounded-xl bg-overlay/[0.06] px-3 text-xs font-medium text-zinc-200 transition-colors hover:bg-overlay/10"
              >
                {queuePaused ? (
                  <Play className="h-3.5 w-3.5" aria-hidden="true" />
                ) : (
                  <Pause className="h-3.5 w-3.5" aria-hidden="true" />
                )}
                {queuePaused ? t('queue.resume') : t('queue.pause')}
              </button>
            )}
            {startable > 0 && (
              <button
                type="button"
                onClick={onStartAll}
                className="hidden h-9 items-center gap-1.5 rounded-xl bg-accent-500 px-4 text-xs font-semibold text-zinc-950 transition-transform hover:bg-accent-400 active:scale-95 sm:inline-flex"
              >
                <Play className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
                {ctaLabel}
              </button>
            )}
            {finished > 0 && (
              <button
                type="button"
                onClick={onClearFinished}
                className="inline-flex h-9 items-center gap-1.5 rounded-lg px-2 text-xs text-zinc-400 transition-colors hover:text-rose-300"
              >
                <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                {t('queue.clear')}
              </button>
            )}
          </div>
        </div>
      )}

      {jobIds.length > 0 && (
        <ul ref={listRef} className="flex flex-col gap-3">
          {topPad > 0 && <li aria-hidden="true" style={{ height: topPad }} />}
          <AnimatePresence mode="popLayout" initial={false}>
            {visibleIds.map((id) => (
              <FileCardRow key={id} id={id} />
            ))}
          </AnimatePresence>
          {bottomPad > 0 && <li aria-hidden="true" style={{ height: bottomPad }} />}
        </ul>
      )}

      {/* One-handed mobile sticky primary CTA bar */}
      {startable > 0 && (
        <div className="fixed inset-x-0 bottom-0 z-30 border-t border-overlay/10 bg-ink-950/95 px-4 pb-[calc(env(safe-area-inset-bottom)+0.75rem)] pt-3 backdrop-blur-md sm:hidden">
          <button
            type="button"
            onClick={onStartAll}
            className="inline-flex h-12 w-full items-center justify-center gap-2 rounded-2xl bg-accent-500 text-sm font-semibold text-zinc-950 shadow-glow active:scale-[0.99]"
          >
            <Play className="h-4 w-4 fill-current" aria-hidden="true" />
            {ctaLabel}
          </button>
        </div>
      )}
    </section>
  )
}
