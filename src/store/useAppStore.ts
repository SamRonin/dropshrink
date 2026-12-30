import { create } from 'zustand'

import type {
  AppSettings,
  FfmpegStatus,
  Job,
  JobMode,
  JobProgress,
  JobUpdate,
  Preset,
  RecoveryJobEntry,
  ResourcePolicy,
  ThemeMode,
  UiMode,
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

const UI_MODE_STORAGE_KEY = 'dropshrink:uiMode'

function loadInitialUiMode(): UiMode {
  try {
    const raw = typeof localStorage !== 'undefined' ? localStorage.getItem(UI_MODE_STORAGE_KEY) : null
    return raw === 'advanced' ? 'advanced' : 'simple'
  } catch {
    return 'simple'
  }
}

function persistUiMode(mode: UiMode): void {
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(UI_MODE_STORAGE_KEY, mode)
    }
  } catch {
    /* ignore storage restrictions */
  }
}

interface AppState {
  // Preferences
  lang: Lang
  setLang: (lang: Lang) => void

  uiMode: UiMode
  setUiMode: (mode: UiMode) => void

  mode: JobMode
  setMode: (mode: JobMode) => void

  preset: Preset
  setPreset: (preset: Preset) => void

  targetFormat: string
  setTargetFormat: (format: string) => void

  // Backend state
  ffmpeg: FfmpegStatus | null
  setFfmpeg: (status: FfmpegStatus | null) => void

  resourcePolicy: ResourcePolicy | null
  setResourcePolicy: (policy: ResourcePolicy | null) => void

  queuePaused: boolean
  setQueuePaused: (paused: boolean) => void

  recoveryJobs: RecoveryJobEntry[]
  setRecoveryJobs: (jobs: RecoveryJobEntry[]) => void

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

  // Queue structural state + decoupled high-frequency progress map
  jobs: Job[]
  jobProgress: Record<string, JobProgress>
  addJobs: (jobs: Job[]) => void
  replaceJobs: (jobs: Job[]) => void
  applyUpdate: (update: JobUpdate) => void
  applyProgressBatch: (updates: JobUpdate[]) => void
  setReadyPreset: (preset: Preset) => void
  setReadyConfig: (preset: Preset, mode: JobMode, targetFormat: string | null) => void
  resetJob: (id: string) => void
  removeJob: (id: string) => void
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

function progressFromJob(job: Job): JobProgress {
  return {
    progress: job.progress,
    etaSecs: job.etaSecs,
    fps: job.fps,
    kbps: job.kbps,
  }
}

export function isProgressOnlyUpdate(update: JobUpdate): boolean {
  return (
    update.status === undefined &&
    update.inputSize === undefined &&
    update.outputPath === undefined &&
    update.outputSize === undefined &&
    update.warning === undefined &&
    update.error === undefined &&
    update.saveStatus === undefined &&
    update.metrics === undefined
  )
}

export const useAppStore = create<AppState>((set) => ({
  lang: 'fa',
  setLang: (lang) => set({ lang }),

  uiMode: loadInitialUiMode(),
  setUiMode: (uiMode) => {
    persistUiMode(uiMode)
    set({ uiMode })
  },

  mode: 'compress',
  setMode: (mode) => set({ mode }),

  preset: 'balanced',
  setPreset: (preset) => set({ preset }),

  targetFormat: 'mp4',
  setTargetFormat: (targetFormat) => set({ targetFormat }),

  ffmpeg: null,
  setFfmpeg: (ffmpeg) => set({ ffmpeg }),

  resourcePolicy: null,
  setResourcePolicy: (resourcePolicy) => set({ resourcePolicy }),

  queuePaused: false,
  setQueuePaused: (queuePaused) => set({ queuePaused }),

  recoveryJobs: [],
  setRecoveryJobs: (recoveryJobs) => set({ recoveryJobs }),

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
  jobProgress: {},
  addJobs: (incoming) =>
    set((state) => {
      const known = new Set(state.jobs.map((j) => j.id))
      const fresh = incoming.filter((j) => !known.has(j.id))
      if (fresh.length === 0) return {}
      const nextProgress = { ...state.jobProgress }
      for (const job of fresh) {
        nextProgress[job.id] = progressFromJob(job)
      }
      return {
        jobs: [...state.jobs, ...fresh],
        jobProgress: nextProgress,
      }
    }),
  replaceJobs: (jobs) => {
    const nextProgress: Record<string, JobProgress> = {}
    for (const job of jobs) {
      nextProgress[job.id] = progressFromJob(job)
    }
    set({ jobs, jobProgress: nextProgress })
  },
  applyProgressBatch: (updates) =>
    set((state) => {
      if (updates.length === 0) return {}
      let changed = false
      let nextProgress = state.jobProgress
      for (const update of updates) {
        const target = state.jobs.find((job) => job.id === update.id)
        if (!target) continue
        if (update.generation !== undefined && update.generation < target.generation) {
          continue
        }
        if (isFinished(target.status)) continue
        const prev = nextProgress[update.id] ?? progressFromJob(target)
        const next: JobProgress = {
          progress: update.progress === undefined ? prev.progress : update.progress,
          etaSecs: update.etaSecs === undefined ? prev.etaSecs : update.etaSecs,
          fps: update.fps === undefined ? prev.fps : update.fps,
          kbps: update.kbps === undefined ? prev.kbps : update.kbps,
        }
        if (
          next.progress === prev.progress &&
          next.etaSecs === prev.etaSecs &&
          next.fps === prev.fps &&
          next.kbps === prev.kbps
        ) {
          continue
        }
        if (!changed) {
          nextProgress = { ...state.jobProgress }
          changed = true
        }
        nextProgress[update.id] = next
      }
      // Deliberately returns ONLY `jobProgress` so `jobs` keeps its exact
      // reference and QueueList/FileCard identity rows do not re-render.
      return changed ? { jobProgress: nextProgress } : {}
    }),
  applyUpdate: (update) =>
    set((state) => {
      const target = state.jobs.find((job) => job.id === update.id)
      if (!target) return {}
      if (update.generation !== undefined && update.generation < target.generation) {
        return {}
      }
      const isNewGeneration =
        update.generation !== undefined && update.generation > target.generation
      if (
        !isNewGeneration &&
        isFinished(target.status) &&
        update.status !== undefined &&
        !isFinished(update.status)
      ) {
        return {}
      }
      const prevProg = state.jobProgress[update.id] ?? progressFromJob(target)
      const nextProg: JobProgress = {
        progress: update.progress === undefined ? prevProg.progress : update.progress,
        etaSecs: update.etaSecs === undefined ? prevProg.etaSecs : update.etaSecs,
        fps: update.fps === undefined ? prevProg.fps : update.fps,
        kbps: update.kbps === undefined ? prevProg.kbps : update.kbps,
      }
      const hasProgChange =
        nextProg.progress !== prevProg.progress ||
        nextProg.etaSecs !== prevProg.etaSecs ||
        nextProg.fps !== prevProg.fps ||
        nextProg.kbps !== prevProg.kbps

      const nextJobProgress = hasProgChange
        ? { ...state.jobProgress, [update.id]: nextProg }
        : state.jobProgress

      return {
        jobProgress: nextJobProgress,
        jobs: state.jobs.map((job) =>
          job.id === update.id
            ? {
                ...job,
                status: update.status ?? job.status,
                generation: isNewGeneration ? update.generation! : job.generation,
                progress: nextProg.progress,
                etaSecs: nextProg.etaSecs,
                fps: nextProg.fps,
                kbps: nextProg.kbps,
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
                saveStatus:
                  update.saveStatus === undefined
                    ? job.saveStatus
                    : update.saveStatus,
                metrics:
                  update.metrics === undefined ? job.metrics : update.metrics,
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
  setReadyConfig: (preset, mode, targetFormat) =>
    set((state) => ({
      jobs: state.jobs.map((job) =>
        job.status === 'ready' || job.status === 'importing'
          ? {
              ...job,
              preset,
              mode,
              targetFormat: mode === 'convert' ? targetFormat : null,
            }
          : job,
      ),
    })),
  resetJob: (id) =>
    set((state) => ({
      jobProgress: {
        ...state.jobProgress,
        [id]: { progress: null, etaSecs: null, fps: null, kbps: null },
      },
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
              saveStatus: null,
              metrics: null,
            }
          : job,
      ),
    })),
  removeJob: (id) =>
    set((state) => {
      const nextProgress = { ...state.jobProgress }
      delete nextProgress[id]
      return {
        jobProgress: nextProgress,
        jobs: state.jobs.filter((j) => j.id !== id),
        previewJobId: state.previewJobId === id ? null : state.previewJobId,
      }
    }),
  removeJobs: (ids) => {
    const gone = new Set(ids)
    set((state) => {
      const nextProgress = { ...state.jobProgress }
      for (const id of ids) delete nextProgress[id]
      return {
        jobProgress: nextProgress,
        jobs: state.jobs.filter((j) => !gone.has(j.id)),
        previewJobId:
          state.previewJobId && gone.has(state.previewJobId) ? null : state.previewJobId,
      }
    })
  },
  clearFinished: () =>
    set((state) => {
      const remaining = state.jobs.filter((j) => !isFinished(j.status))
      const keepIds = new Set(remaining.map((j) => j.id))
      const nextProgress: Record<string, JobProgress> = {}
      for (const [id, val] of Object.entries(state.jobProgress)) {
        if (keepIds.has(id)) nextProgress[id] = val
      }
      const stillOpen = remaining.some((j) => j.id === state.previewJobId)
      return {
        jobs: remaining,
        jobProgress: nextProgress,
        previewJobId: stillOpen ? state.previewJobId : null,
      }
    }),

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

export function activeJobCount(jobs: Job[]): number {
  return jobs.filter(
    (j) =>
      j.status === 'queued' ||
      j.status === 'probing' ||
      j.status === 'processing' ||
      j.status === 'canceling',
  ).length
}

export function readyJobCount(jobs: Job[]): number {
  return jobs.filter((j) => j.status === 'ready').length
}

export function startableJobCount(jobs: Job[]): number {
  return jobs.filter((j) => j.status === 'ready' || j.status === 'importing').length
}

export function finishedJobCount(jobs: Job[]): number {
  return jobs.filter((j) => isFinished(j.status)).length
}
