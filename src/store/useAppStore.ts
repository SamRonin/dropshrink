import { create } from 'zustand'

import type {
  AppSettings,
  FfmpegStatus,
  Job,
  JobUpdate,
  Preset,
  ThemeMode,
  UpdateInfo,
} from '../types'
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

  themePreview: ThemeMode | null
  setThemePreview: (theme: ThemeMode | null) => void

  settingsOpen: boolean
  setSettingsOpen: (open: boolean) => void

  appVersion: string | null
  setAppVersion: (version: string | null) => void

  defaultOutputDir: string | null
  setDefaultOutputDir: (dir: string | null) => void

  // In-app updater
  updateInfo: UpdateInfo | null
  setUpdateInfo: (info: UpdateInfo | null) => void
  updateModalOpen: boolean
  setUpdateModalOpen: (open: boolean) => void

  // Preview & compare dialog
  previewJobId: string | null
  setPreviewJobId: (id: string | null) => void

  // Queue
  jobs: Job[]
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

export const useAppStore = create<AppState>((set) => ({
  lang: 'fa',
  setLang: (lang) => set({ lang }),

  preset: 'telegram',
  setPreset: (preset) => set({ preset }),

  ffmpeg: null,
  setFfmpeg: (ffmpeg) => set({ ffmpeg }),

  settings: null,
  setSettings: (settings) => set({ settings, themePreview: null }),

  themePreview: null,
  setThemePreview: (themePreview) => set({ themePreview }),

  settingsOpen: false,
  setSettingsOpen: (settingsOpen) =>
    set((state) => ({
      settingsOpen,
      themePreview: settingsOpen ? state.themePreview : null,
    })),

  appVersion: null,
  setAppVersion: (appVersion) => set({ appVersion }),

  defaultOutputDir: null,
  setDefaultOutputDir: (defaultOutputDir) => set({ defaultOutputDir }),

  updateInfo: null,
  setUpdateInfo: (updateInfo) => set({ updateInfo }),
  updateModalOpen: false,
  setUpdateModalOpen: (updateModalOpen) => set({ updateModalOpen }),

  previewJobId: null,
  setPreviewJobId: (previewJobId) => set({ previewJobId }),

  jobs: [],
  addJobs: (incoming) =>
    set((state) => {
      const known = new Set(state.jobs.map((j) => j.id))
      const fresh = incoming.filter((j) => !known.has(j.id))
      return { jobs: [...state.jobs, ...fresh] }
    }),
  applyUpdate: (update) =>
    set((state) => {
      const target = state.jobs.find((job) => job.id === update.id)
      // Events for jobs the UI no longer knows about (removed or cleared on
      // either side) must never re-create or mutate phantom state.
      if (!target) return {}
      // Events from a superseded attempt (older generation than the one the
      // job is on) must be ignored entirely — a stale worker may still emit
      // progress or a terminal event after a retry started.
      if (update.generation !== undefined && update.generation < target.generation) {
        return {}
      }
      const isNewGeneration =
        update.generation !== undefined && update.generation > target.generation
      // A late non-terminal event (e.g. a progress tick racing with the kill
      // of the ffmpeg process) must not un-finish a finished job. Events that
      // open a new generation (retry) are exempt — they legitimately reset it.
      if (
        !isNewGeneration &&
        isFinished(target.status) &&
        update.status !== undefined &&
        !isFinished(update.status)
      ) {
        return {}
      }
      return {
        jobs: state.jobs.map((job) =>
          job.id === update.id
            ? {
                ...job,
                status: update.status ?? job.status,
                generation:
                  update.generation !== undefined && update.generation > job.generation
                    ? update.generation
                    : job.generation,
                progress:
                  update.progress === undefined ? job.progress : update.progress,
                etaSecs:
                  update.etaSecs === undefined ? job.etaSecs : update.etaSecs,
                fps: update.fps === undefined ? job.fps : update.fps,
                kbps: update.kbps === undefined ? job.kbps : update.kbps,
                inputSize:
                  update.inputSize === undefined ? job.inputSize : update.inputSize,
                outputPath:
                  update.outputPath === undefined
                    ? job.outputPath
                    : update.outputPath,
                outputSize:
                  update.outputSize === undefined
                    ? job.outputSize
                    : update.outputSize,
                warning:
                  update.warning === undefined ? job.warning : update.warning,
                error: update.error === undefined ? job.error : update.error,
              }
            : job,
        ),
      }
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

/** Selector helper: jobs the user can start (ready, or still importing and
 *  auto-starting once the import finishes). */
export function startableJobCount(jobs: Job[]): number {
  return jobs.filter((j) => j.status === 'ready' || j.status === 'importing').length
}

/** Selector helper: number of finished jobs (done/error/canceled). */
export function finishedJobCount(jobs: Job[]): number {
  return jobs.filter((j) => isFinished(j.status)).length
}
