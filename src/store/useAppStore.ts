import { create } from 'zustand'

import type { AppSettings, FfmpegStatus, Job, JobUpdate, Preset } from '../types'
import type { Lang } from '../i18n'

export type ToastKind = 'success' | 'error' | 'info'

export interface ToastItem {
  id: number
  kind: ToastKind
  message: string
}

let toastSeq = 1

interface AppState {
  // Preferences
  lang: Lang
  setLang: (lang: Lang) => void

  preset: Preset
  setPreset: (preset: Preset) => void

  // Backend state
  ffmpeg: FfmpegStatus | null
  setFfmpeg: (status: FfmpegStatus | null) => void

  settings: AppSettings | null
  setSettings: (settings: AppSettings) => void

  settingsOpen: boolean
  setSettingsOpen: (open: boolean) => void

  // Preview & compare dialog
  previewJobId: string | null
  setPreviewJobId: (id: string | null) => void

  // Queue
  jobs: Job[]
  /**
   * Job updates that arrived before the UI registered their job (an Android
   * import can finish before `enqueue_files` returns to the frontend). They are
   * replayed by `addJobs` instead of being dropped. Bounded, see EARLY_UPDATE_IDS_MAX.
   */
  earlyUpdates: Record<string, JobUpdate[]>
  addJobs: (jobs: Job[]) => void
  applyUpdate: (update: JobUpdate) => void
  /** Update preset on all unstarted (ready/importing) jobs. */
  setReadyPreset: (preset: Preset) => void
  /** Reset a finished job to the queued state (retry initiated by the user). */
  resetJob: (id: string) => void
  removeJob: (id: string) => void
  /** Remove several jobs at once (failed enqueue-start cleanup). */
  removeJobs: (ids: string[]) => void
  clearFinished: () => void

  // Dropzone
  isDragging: boolean
  setDragging: (dragging: boolean) => void

  // Toasts
  toasts: ToastItem[]
  toast: (kind: ToastKind, message: string) => void
  dismissToast: (id: number) => void
}

const isFinished = (status: Job['status']) =>
  status === 'done' || status === 'error' || status === 'canceled'

/** Memory guards for updates that wait for their job to be registered. */
const EARLY_UPDATE_IDS_MAX = 256
const EARLY_UPDATES_PER_ID_MAX = 64

/**
 * Merge one backend update into a job. Returns `null` when the update must be
 * ignored (superseded generation, or a non-terminal event for a finished job).
 */
function mergeUpdate(job: Job, update: JobUpdate): Job | null {
  // Events from a superseded attempt (older generation than the one the
  // job is on) must be ignored entirely — a stale worker may still emit
  // progress or a terminal event after a retry started.
  if (update.generation !== undefined && update.generation < job.generation) {
    return null
  }
  const isNewGeneration =
    update.generation !== undefined && update.generation > job.generation
  // A late non-terminal event (e.g. a progress tick racing with the kill
  // of the ffmpeg process) must not un-finish a finished job. Events that
  // open a new generation (retry) are exempt — they legitimately reset it.
  if (
    !isNewGeneration &&
    isFinished(job.status) &&
    update.status !== undefined &&
    !isFinished(update.status)
  ) {
    return null
  }
  return {
    ...job,
    status: update.status ?? job.status,
    generation:
      update.generation !== undefined && update.generation > job.generation
        ? update.generation
        : job.generation,
    progress: update.progress === undefined ? job.progress : update.progress,
    etaSecs: update.etaSecs === undefined ? job.etaSecs : update.etaSecs,
    fps: update.fps === undefined ? job.fps : update.fps,
    kbps: update.kbps === undefined ? job.kbps : update.kbps,
    inputSize: update.inputSize === undefined ? job.inputSize : update.inputSize,
    outputPath: update.outputPath === undefined ? job.outputPath : update.outputPath,
    outputSize: update.outputSize === undefined ? job.outputSize : update.outputSize,
    warning: update.warning === undefined ? job.warning : update.warning,
    error: update.error === undefined ? job.error : update.error,
  }
}

export const useAppStore = create<AppState>((set) => ({
  lang: 'fa',
  setLang: (lang) => set({ lang }),

  preset: 'telegram',
  setPreset: (preset) => set({ preset }),

  ffmpeg: null,
  setFfmpeg: (ffmpeg) => set({ ffmpeg }),

  settings: null,
  setSettings: (settings) => set({ settings }),

  settingsOpen: false,
  setSettingsOpen: (settingsOpen) => set({ settingsOpen }),

  previewJobId: null,
  setPreviewJobId: (previewJobId) => set({ previewJobId }),

  jobs: [],
  earlyUpdates: {},
  addJobs: (incoming) =>
    set((state) => {
      const known = new Set(state.jobs.map((j) => j.id))
      const fresh = incoming.filter((j) => !known.has(j.id))
      if (fresh.length === 0) return {}
      // Replay updates that raced ahead of registration, oldest first.
      const earlyUpdates = { ...state.earlyUpdates }
      const registered = fresh.map((job) => {
        const pending = earlyUpdates[job.id]
        if (!pending) return job
        delete earlyUpdates[job.id]
        return pending.reduce<Job>((current, update) => mergeUpdate(current, update) ?? current, job)
      })
      return { jobs: [...state.jobs, ...registered], earlyUpdates }
    }),
  applyUpdate: (update) =>
    set((state) => {
      const index = state.jobs.findIndex((job) => job.id === update.id)
      if (index === -1) {
        // The job is not registered (yet). During an Android import the copy can
        // finish before the UI has the job: keep the update for `addJobs`.
        // Ids the UI never registers (removed or cleared) stay bounded.
        const earlyUpdates = { ...state.earlyUpdates }
        // Progress ticks can pile up; the terminal event comes last, so the
        // oldest entries are the ones to drop.
        const pending = [...(earlyUpdates[update.id] ?? []), update]
        earlyUpdates[update.id] = pending.slice(-EARLY_UPDATES_PER_ID_MAX)
        const ids = Object.keys(earlyUpdates)
        if (ids.length > EARLY_UPDATE_IDS_MAX) {
          delete earlyUpdates[ids[0]]
        }
        return { earlyUpdates }
      }
      const merged = mergeUpdate(state.jobs[index], update)
      if (!merged) return {}
      const jobs = state.jobs.slice()
      jobs[index] = merged
      return { jobs }
    }),
  setReadyPreset: (preset) =>
    set((state) => ({
      jobs: state.jobs.map((job) =>
        job.status === 'ready' || job.status === 'importing'
          ? { ...job, preset }
          : job,
      ),
    })),
  resetJob: (id) =>
    set((state) => ({
      jobs: state.jobs.map((job) =>
        job.id === id
          ? {
              ...job,
              status: 'queued',
              progress: null,
              etaSecs: null,
              fps: null,
              kbps: null,
              outputPath: null,
              outputSize: null,
              warning: null,
              error: null,
            }
          : job,
      ),
    })),
  removeJob: (id) => set((state) => ({ jobs: state.jobs.filter((j) => j.id !== id) })),
  removeJobs: (ids) => {
    const gone = new Set(ids)
    set((state) => ({ jobs: state.jobs.filter((j) => !gone.has(j.id)) }))
  },
  clearFinished: () => set((state) => ({ jobs: state.jobs.filter((j) => !isFinished(j.status)) })),

  isDragging: false,
  setDragging: (isDragging) => set({ isDragging }),

  toasts: [],
  toast: (kind, message) =>
    set((state) => ({
      toasts: [...state.toasts, { id: toastSeq++, kind, message }].slice(-4),
    })),
  dismissToast: (id) =>
    set((state) => ({ toasts: state.toasts.filter((t) => t.id !== id) })),
}))

/** Selector helper: number of jobs currently queued/processing. */
export function activeJobCount(jobs: Job[]): number {
  return jobs.filter(
    (j) =>
      j.status === 'queued' ||
      j.status === 'probing' ||
      j.status === 'processing' ||
      j.status === 'canceling',
  ).length
}

/** Selector helper: number of jobs ready for the user to start. */
export function readyJobCount(jobs: Job[]): number {
  return jobs.filter((j) => j.status === 'ready').length
}

/**
 * Selector helper: jobs the user can start now — ready ones, plus ones still
 * importing (they start as soon as their import finishes).
 */
export function startableJobCount(jobs: Job[]): number {
  return jobs.filter((j) => j.status === 'ready' || j.status === 'importing').length
}

/** Selector helper: number of finished jobs (done/error/canceled). */
export function finishedJobCount(jobs: Job[]): number {
  return jobs.filter((j) => isFinished(j.status)).length
}
