import { forwardRef, memo, useEffect, useRef, useState } from 'react'
import { convertFileSrc } from '@tauri-apps/api/core'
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
  Info,
  Loader2,
  Music,
  Play,
  RotateCcw,
  Share2,
  X,
} from 'lucide-react'
import type { LucideIcon } from 'lucide-react'

import type { Job, JobStatus } from '../types'
import { JobProgressSection } from './JobProgressSection'
import {
  api,
  fileExtension,
  getAndroidBridge,
  isMobilePlatform,
  startAndroidServiceIfAvailable,
} from '../lib/tauri'
import { hapticTap } from '../lib/haptics'
import { STATUS_LABEL_KEYS, jobActions, translateBackendError } from '../lib/jobActions'
import { formatBytes, formatNumber, reductionPercent } from '../lib/format'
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

export const FileCard = memo(
  forwardRef<HTMLLIElement, FileCardProps>(function FileCard({ job }, ref) {
    const { t, lang } = useI18n()
    const resetJob = useAppStore((s) => s.resetJob)
    const removeJob = useAppStore((s) => s.removeJob)
    const setPreviewJobId = useAppStore((s) => s.setPreviewJobId)
    const autoSave = useAppStore((s) => s.settings?.autoSave ?? true)
    const allowThumbnails = useAppStore((s) => s.resourcePolicy?.allowThumbnails ?? true)
    const uiMode = useAppStore((s) => s.uiMode)
    const toast = useAppStore((s) => s.toast)

    const [thumbUrl, setThumbUrl] = useState<string | null>(null)
    const [showDetails, setShowDetails] = useState(false)
    const thumbRequestedForRef = useRef<string | null>(null)

    const isMobile = isMobilePlatform()
    const useSaveAction = isMobile || !autoSave
    const canShare = isMobile && Boolean(getAndroidBridge()?.shareFile)

    const visual = statusVisual(job.status, t)
    const StatusIcon = visual.icon

    const { canStart, canCancel, canReveal, canCompare, canRetry, canRemove } =
      jobActions(job)

    const isImporting = job.status === 'importing'

    // Lazy, cached, pressure-aware thumbnail fetched once per input file
    // (avoids redundant IPC calls on queued -> probing -> processing -> done).
    useEffect(() => {
      if (
        !allowThumbnails ||
        job.kind === 'audio' ||
        isImporting ||
        !job.inputPath ||
        typeof api.getThumbnail !== 'function' ||
        thumbRequestedForRef.current === job.inputPath
      ) {
        return
      }
      thumbRequestedForRef.current = job.inputPath
      let active = true
      api
        .getThumbnail(job.inputPath, job.kind)
        .then((path) => {
          if (active && path) setThumbUrl(convertFileSrc(path))
        })
        .catch(() => {
          /* gracefully keep vector media icon */
        })
      return () => {
        active = false
      }
    }, [allowThumbnails, job.inputPath, job.kind, isImporting])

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
          if (isMobile || destUri.startsWith('content://')) {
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

    const onShare = () => {
      if (!job.outputPath) return
      hapticTap()
      const fileName = job.outputPath.split(/[\\/]/).pop() ?? `ds-${job.fileName}`
      const res = getAndroidBridge()?.shareFile?.(job.outputPath, fileName) ?? 'error:unavailable'
      if (res.startsWith('error:')) {
        toast('error', res)
      }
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
          resetJob(job.id)
          toast('success', t('toast.retried'))
        })
        .catch(showError)
    }

    const onRemove = () => {
      api
        .removeJob(job.id)
        .then(() => removeJob(job.id))
        .catch(showError)
    }

    const metrics = job.metrics
    const hasMetrics = Boolean(
      metrics &&
        (metrics.encoderUsed ||
          metrics.importMs != null ||
          metrics.probeMs != null ||
          metrics.encodeMs != null),
    )

    return (
      <motion.li
        ref={ref}
        initial={{ opacity: 0, y: isMobile ? 4 : 8 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0 }}
        transition={{ duration: isMobile ? 0.1 : 0.14, ease: 'easeOut' }}
        className="list-none"
      >
        <div className="panel panel-card p-3.5 sm:p-4">
          {/* Row 1 — identity + cached thumbnail */}
          <div className="flex items-start gap-3">
            <div
              className={`relative flex h-11 w-11 shrink-0 items-center justify-center overflow-hidden rounded-xl ${
                job.kind === 'video'
                  ? 'bg-accent-400/10 text-accent-300'
                  : job.kind === 'audio'
                    ? 'bg-sky-400/10 text-sky-300'
                    : 'bg-amber-400/10 text-amber-300'
              }`}
            >
              {thumbUrl ? (
                <img
                  src={thumbUrl}
                  alt=""
                  loading="lazy"
                  decoding="async"
                  onError={() => setThumbUrl(null)}
                  className="h-full w-full object-cover"
                />
              ) : job.kind === 'video' ? (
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
                    <span className="font-medium text-zinc-300">
                      {formatBytes(job.outputSize, lang)}
                    </span>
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

          {/* Row 2 — status badges */}
          <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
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
            {job.status === 'done' && job.saveStatus === 'saving' && (
              <span className="rounded-full bg-accent-400/10 px-2 py-0.5 text-[10px] text-accent-300">
                {t('save.status.saving')}
              </span>
            )}
            {job.status === 'done' && job.saveStatus === 'saved' && (
              <span className="rounded-full bg-emerald-400/10 px-2 py-0.5 text-[10px] text-emerald-300">
                {t('save.status.saved')}
              </span>
            )}
            {job.status === 'done' && job.saveStatus === 'error' && (
              <span className="rounded-full bg-rose-400/10 px-2 py-0.5 text-[10px] text-rose-300">
                {t('save.status.error')}
              </span>
            )}
            {uiMode === 'advanced' && metrics?.encoderUsed && (
              <span
                dir="ltr"
                className="rounded-full bg-overlay/[0.04] px-2 py-0.5 font-mono text-[10px] text-zinc-500"
              >
                {metrics.encoderUsed}
              </span>
            )}
          </div>

          {/* Isolated high-frequency progress section */}
          <JobProgressSection
            jobId={job.id}
            fileName={job.fileName}
            status={job.status}
            fallback={{
              progress: job.progress,
              etaSecs: job.etaSecs,
              fps: job.fps,
              kbps: job.kbps,
            }}
          />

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
                {job.warning.split('\n').map((line, index) => (
                  <span key={index} className="block">
                    {line.startsWith('warning.') ? t(line) : line}
                  </span>
                ))}
              </span>
            </div>
          )}

          {showDetails && hasMetrics && (
            <div
              dir="ltr"
              className="mt-2 flex flex-wrap gap-x-3 gap-y-1 rounded-lg bg-ink-900 px-2.5 py-1.5 font-mono text-[10px] text-zinc-400"
            >
              {metrics?.encoderUsed && <span>enc: {metrics.encoderUsed}</span>}
              {metrics?.importMs != null && <span>import: {metrics.importMs}ms</span>}
              {metrics?.probeMs != null && <span>probe: {metrics.probeMs}ms</span>}
              {metrics?.encodeMs != null && <span>encode: {metrics.encodeMs}ms</span>}
              {metrics?.hwFallbackReason && (
                <span className="text-amber-300">fallback: {metrics.hwFallbackReason}</span>
              )}
            </div>
          )}

          {/* Row 3 — consistent action hierarchy */}
          <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-overlay/[0.04] pt-2.5">
            <div className="flex items-center gap-1">
              {hasMetrics && uiMode === 'advanced' && (
                <button
                  type="button"
                  className="icon-btn h-8 w-8"
                  aria-label={t('card.details')}
                  title={t('card.details')}
                  onClick={() => setShowDetails((v) => !v)}
                >
                  <Info className="h-3.5 w-3.5" aria-hidden="true" />
                </button>
              )}
            </div>

            <div className="flex items-center gap-1.5">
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
              {canReveal && canShare && (
                <button
                  type="button"
                  className="icon-btn"
                  aria-label={t('card.share')}
                  title={t('card.share')}
                  onClick={onShare}
                >
                  <Share2 className="h-4 w-4" aria-hidden="true" />
                </button>
              )}
              {canReveal && (
                <button
                  type="button"
                  className="inline-flex h-9 items-center gap-1.5 rounded-xl bg-overlay/[0.06] px-3 text-xs font-medium text-zinc-100 transition-colors hover:bg-overlay/10"
                  aria-label={useSaveAction ? t('card.save') : t('card.showInFolder')}
                  onClick={() => void onReveal()}
                >
                  {useSaveAction ? (
                    <Download className="h-3.5 w-3.5" aria-hidden="true" />
                  ) : (
                    <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                  )}
                  <span className="hidden sm:inline">
                    {useSaveAction ? t('card.save') : t('card.showInFolder')}
                  </span>
                </button>
              )}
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
        </div>
      </motion.li>
    )
  }),
)
