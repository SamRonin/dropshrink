import { forwardRef, memo } from 'react'
import { save as saveDialog } from '@tauri-apps/plugin-dialog'
import { motion } from 'framer-motion'
import {
  AlertTriangle,
  ArrowRight,
  Ban,
  Check,
  Clock,
  Columns2,
  Download,
  Film,
  FolderOpen,
  Image as ImageIcon,
  Loader2,
  Music,
  Play,
  RotateCcw,
  X,
} from 'lucide-react'
import type { LucideIcon } from 'lucide-react'

import type { Job, JobStatus } from '../types'
import {
  api,
  fileExtension,
  isMobilePlatform,
  startAndroidServiceIfAvailable,
} from '../lib/tauri'
import { hapticTap } from '../lib/haptics'
import { STATUS_LABEL_KEYS, jobActions, translateBackendError } from '../lib/jobActions'
import {
  formatBytes,
  formatEta,
  formatNumber,
  formatPercent,
  reductionPercent,
} from '../lib/format'
import { useI18n } from '../i18n'
import { useAppStore } from '../store/useAppStore'

interface FileCardProps {
  job: Job
}

interface StatusVisual {
  icon: LucideIcon
  label: string
  spin: boolean
}

const PILL_CLASSES: Record<JobStatus, string> = {
  importing: 'bg-accent-400/10 text-accent-300',
  ready: 'bg-emerald-400/10 text-emerald-300',
  queued: 'bg-overlay/5 text-zinc-400',
  probing: 'bg-overlay/5 text-zinc-400',
  processing: 'bg-accent-400/10 text-accent-300',
  canceling: 'bg-amber-400/10 text-amber-300',
  done: 'bg-emerald-400/10 text-emerald-300',
  error: 'bg-rose-400/10 text-rose-300',
  canceled: 'bg-overlay/5 text-zinc-400',
}

function statusVisual(status: Job['status'], t: (key: string) => string): StatusVisual {
  switch (status) {
    case 'importing':
      return { icon: Loader2, label: t(STATUS_LABEL_KEYS.importing), spin: true }
    case 'ready':
      return { icon: Clock, label: t(STATUS_LABEL_KEYS.ready), spin: false }
    case 'queued':
      return { icon: Clock, label: t(STATUS_LABEL_KEYS.queued), spin: false }
    case 'probing':
      return { icon: Loader2, label: t(STATUS_LABEL_KEYS.probing), spin: true }
    case 'processing':
      return { icon: Loader2, label: t(STATUS_LABEL_KEYS.processing), spin: true }
    case 'canceling':
      return { icon: Ban, label: t(STATUS_LABEL_KEYS.canceling), spin: true }
    case 'done':
      return { icon: Check, label: t(STATUS_LABEL_KEYS.done), spin: false }
    case 'error':
      return { icon: AlertTriangle, label: t(STATUS_LABEL_KEYS.error), spin: false }
    case 'canceled':
      return { icon: Ban, label: t(STATUS_LABEL_KEYS.canceled), spin: false }
  }
}

const clampPercent = (value: number): number => Math.max(0, Math.min(100, value))

export const FileCard = memo(
  forwardRef<HTMLLIElement, FileCardProps>(function FileCard({ job }, ref) {
  const { t, lang } = useI18n()
  const resetJob = useAppStore((s) => s.resetJob)
  const removeJob = useAppStore((s) => s.removeJob)
  const setPreviewJobId = useAppStore((s) => s.setPreviewJobId)
  const autoSave = useAppStore((s) => s.settings?.autoSave ?? true)
  const toast = useAppStore((s) => s.toast)

  const useSaveAction = isMobilePlatform() || !autoSave

  const visual = statusVisual(job.status, t)
  const StatusIcon = visual.icon
  const percentSuffix = lang === 'fa' ? '٪' : '%'

  const { canStart, canCancel, canReveal, canCompare, canRetry, canRemove } =
    jobActions(job)

  const showError = (err: unknown) => {
    toast('error', translateBackendError(String(err), t))
  }

  const onStart = () => {
    hapticTap()
    startAndroidServiceIfAvailable()
    api
      .startJobs([job.id])
      .then(() => toast('success', t('toast.started')))
      .catch(showError)
  }

  const onCancel = () => {
    hapticTap()
    api.cancelJob(job.id).catch(showError)
  }

  const onReveal = async () => {
    const target = job.outputPath ?? job.inputPath
    if (useSaveAction && job.outputPath) {
      try {
        const fileName = job.outputPath.split(/[\\/]/).pop() ?? `ds-${job.fileName}`
        const ext = fileExtension(fileName)
        const destUri = await saveDialog({
          defaultPath: fileName,
          filters: ext ? [{ name: ext.toUpperCase(), extensions: [ext] }] : undefined,
        })
        if (!destUri) return
        if (isMobilePlatform() || destUri.startsWith('content://')) {
          await api.saveOutputToUri(job.outputPath, destUri)
        } else {
          await api.saveOutputToPath(job.outputPath, destUri)
        }
        toast('success', t('toast.saved'))
      } catch (err) {
        const msg = String(err)
        if (/cancel/i.test(msg)) return
        showError(err)
      }
      return
    }
    api.revealPath(target).catch(() => undefined)
  }

  const onCompare = () => {
    setPreviewJobId(job.id)
  }

  const onRetry = () => {
    hapticTap()
    startAndroidServiceIfAvailable()
    api
      .retryJob(job.id)
      .then(() => {
        // The backend's own `queued` event is ignored for finished jobs by the
        // store guard, so the user-initiated reset happens here.
        resetJob(job.id)
        toast('success', t('toast.retried'))
      })
      .catch(showError)
  }

  const onRemove = () => {
    // Sync the backend registry first — a successful removal frees the
    // Rust-side entry; only then does the card disappear from the UI.
    api
      .removeJob(job.id)
      .then(() => removeJob(job.id))
      .catch(showError)
  }

  return (
    <motion.li
      ref={ref}
      initial={{ opacity: 0, y: 10 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.97 }}
      transition={{ duration: 0.16, ease: 'easeOut' }}
      className="list-none will-change-transform"
    >
      <div className="panel p-4">
        {/* Row 1 — identity */}
        <div className="flex items-start gap-3">
          <div
            className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-xl ${
              job.kind === 'video'
                ? 'bg-accent-400/10 text-accent-300'
                : job.kind === 'audio'
                  ? 'bg-sky-400/10 text-sky-300'
                  : 'bg-amber-400/10 text-amber-300'
            }`}
          >
            {job.kind === 'video' ? (
              <Film className="h-5 w-5" aria-hidden="true" />
            ) : job.kind === 'audio' ? (
              <Music className="h-5 w-5" aria-hidden="true" />
            ) : (
              <ImageIcon className="h-5 w-5" aria-hidden="true" />
            )}
          </div>
          <div className="min-w-0 flex-1 pt-0.5">
            <p
              className="truncate text-sm font-medium text-zinc-100"
              dir="auto"
              title={job.inputPath}
            >
              {job.fileName}
            </p>
            <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-zinc-500">
              <span>{formatBytes(job.inputSize, lang)}</span>
              {job.status === 'done' && job.outputSize != null && (
                <>
                  <ArrowRight
                    className="h-3 w-3 text-zinc-600 rtl:rotate-180"
                    aria-hidden="true"
                  />
                  <span>{formatBytes(job.outputSize, lang)}</span>
                  <span className="rounded-full bg-emerald-400/10 px-2 py-0.5 font-medium text-emerald-300">
                    {t('card.reduction', {
                      percent: formatNumber(
                        reductionPercent(job.inputSize, job.outputSize),
                        lang,
                      ),
                    })}
                  </span>
                </>
              )}
            </div>
          </div>
        </div>

        {/* Row 2 — progress zone */}
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <span
            className={`inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[11px] font-medium ${PILL_CLASSES[job.status]}`}
          >
            <StatusIcon
              className={`h-3 w-3 ${visual.spin ? 'animate-spin' : ''}`}
              aria-hidden="true"
            />
            {visual.label}
          </span>
          {job.mode === 'convert' && job.targetFormat && (
            <span
              dir="ltr"
              className="rounded-full bg-overlay/[0.06] px-2 py-0.5 font-mono text-[10px] font-semibold uppercase text-zinc-300"
            >
              → {job.targetFormat}
            </span>
          )}
        </div>

        {(job.status === 'processing' || job.status === 'importing') && (
          <>
            <div
              dir="ltr"
              role="progressbar"
              aria-label={job.fileName}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={job.progress != null ? Math.round(clampPercent(job.progress)) : undefined}
              className="mt-2.5 h-1.5 overflow-hidden rounded-full bg-overlay/[0.06]"
            >
              {job.progress != null ? (
                <div
                  className="h-full w-full origin-left rounded-full bg-gradient-to-r from-accent-400 to-emerald-400 transition-transform duration-200 ease-out will-change-transform"
                  style={{ transform: `scaleX(${clampPercent(job.progress) / 100})` }}
                />
              ) : (
                <div className="h-full w-full overflow-hidden rounded-full">
                  <div className="h-full w-1/3 animate-shimmer rounded-full bg-gradient-to-r from-accent-400/70 via-emerald-400/70 to-accent-400/70" />
                </div>
              )}
            </div>
            <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-zinc-500">
              {job.etaSecs != null && (
                <span>{t('card.eta', { time: formatEta(job.etaSecs, lang) })}</span>
              )}
              {job.fps != null && (
                <span>
                  {t('card.processing', {
                    fps: formatNumber(Math.round(job.fps), lang),
                    kbps: formatNumber(job.kbps ?? 0, lang),
                  })}
                </span>
              )}
              {job.progress != null && (
                <span className="font-medium text-zinc-400">
                  {formatPercent(job.progress, lang)}
                  {percentSuffix}
                </span>
              )}
            </div>
          </>
        )}

        {job.error && (
          <p className="mt-2 break-words text-xs text-rose-300/90" dir="auto">
            {job.error.startsWith('error.') ? (
              t(job.error)
            ) : (
              <span className="font-mono text-[11px]">{job.error}</span>
            )}
          </p>
        )}

        {job.warning && (
          <div
            className="mt-2 flex items-start gap-1.5 break-words rounded-lg bg-amber-400/[0.07] px-2.5 py-2 text-xs text-amber-300/90"
            dir="auto"
          >
            <AlertTriangle className="mt-0.5 h-3 w-3 shrink-0" aria-hidden="true" />
            <span>
              {job.warning
                .split('\n')
                .map((line, index) => (
                  <span key={index} className="block">
                    {line.startsWith('warning.') ? t(line) : line}
                  </span>
                ))}
            </span>
          </div>
        )}

        {/* Row 3 — actions */}
        <div className="mt-3 flex items-center justify-end gap-1.5 border-t border-overlay/[0.04] pt-2.5">
          {canStart && (
            <button
              type="button"
              className="inline-flex h-9 items-center gap-1.5 rounded-xl bg-accent-500 px-3.5 text-xs font-semibold text-zinc-950 transition-transform hover:bg-accent-400 active:scale-95"
              aria-label={t('card.start')}
              onClick={onStart}
            >
              <Play className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
              {t('card.start')}
            </button>
          )}
          {canCancel && (
            <button
              type="button"
              className="icon-btn"
              aria-label={t('card.cancel')}
              onClick={onCancel}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          )}
          {canCompare && (
            <button
              type="button"
              className="icon-btn"
              aria-label={t('card.compare')}
              title={t('card.compare')}
              onClick={onCompare}
            >
              <Columns2 className="h-4 w-4" aria-hidden="true" />
            </button>
          )}
          {canReveal && (
            <button
              type="button"
              className="icon-btn"
              aria-label={useSaveAction ? t('card.save') : t('card.showInFolder')}
              onClick={() => void onReveal()}
            >
              {useSaveAction ? (
                <Download className="h-4 w-4" aria-hidden="true" />
              ) : (
                <FolderOpen className="h-4 w-4" aria-hidden="true" />
              )}
            </button>
          )}
          {canRetry && (
            <button
              type="button"
              className="icon-btn"
              aria-label={t('card.retry')}
              onClick={onRetry}
            >
              <RotateCcw className="h-4 w-4" aria-hidden="true" />
            </button>
          )}
          {canRemove && (
            <button
              type="button"
              className="icon-btn"
              aria-label={t('card.remove')}
              onClick={onRemove}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          )}
        </div>
      </div>
    </motion.li>
  )
  }),
)
