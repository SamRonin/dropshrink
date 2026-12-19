import { AnimatePresence } from 'framer-motion'
import { Play, Trash2 } from 'lucide-react'

import { FileCard } from './FileCard'
import { api } from '../lib/tauri'
import { hapticTap } from '../lib/haptics'
import { translateBackendError } from '../lib/jobActions'
import { formatNumber } from '../lib/format'
import { useI18n } from '../i18n'
import { finishedJobCount, startableJobCount, useAppStore } from '../store/useAppStore'

export function QueueList() {
  const { t, lang } = useI18n()
  const jobs = useAppStore((s) => s.jobs)
  const clearFinished = useAppStore((s) => s.clearFinished)
  const toast = useAppStore((s) => s.toast)
  const finished = finishedJobCount(jobs)
  const startable = startableJobCount(jobs)

  const onStartAll = () => {
    // Ready jobs start now; importing jobs are queued by the backend and start
    // by themselves as soon as their import completes.
    const startableIds = jobs
      .filter((j) => j.status === 'ready' || j.status === 'importing')
      .map((j) => j.id)
    if (startableIds.length === 0) return
    hapticTap()
    api
      .startJobs(startableIds)
      .then(() => toast('success', t('toast.started')))
      .catch((err: unknown) => toast('error', translateBackendError(String(err), t)))
  }

  const onClearFinished = () => {
    // Purge the backend registry first, then drop the cards. Keeps the
    // frontend list and the Rust-side job map in sync.
    api
      .clearFinishedJobs()
      .then(() => clearFinished())
      .catch((err: unknown) => toast('error', String(err)))
  }

  // The hero DropZone already covers the empty state.
  if (jobs.length === 0) return null

  return (
    <section aria-label={t('queue.title')}>
      <div className="mb-3 flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <h2 className="text-sm font-medium text-zinc-400">{t('queue.title')}</h2>
          <span className="rounded-full bg-overlay/5 px-2.5 py-0.5 text-xs text-zinc-400">
            {t('queue.count', { count: formatNumber(jobs.length, lang) })}
          </span>
        </div>
        <div className="flex items-center gap-2">
          {startable > 0 && (
            <button
              type="button"
              onClick={onStartAll}
              className="inline-flex h-9 items-center gap-1.5 rounded-xl bg-accent-500 px-3 text-xs font-semibold text-zinc-950 transition-transform hover:bg-accent-400 active:scale-95"
            >
              <Play className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
              {t('queue.startAll')}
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

      <ul className="flex flex-col gap-3">
        <AnimatePresence mode="popLayout" initial={false}>
          {jobs.map((job) => (
            <FileCard key={job.id} job={job} />
          ))}
        </AnimatePresence>
      </ul>
    </section>
  )
}
