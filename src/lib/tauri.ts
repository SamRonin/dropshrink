import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

import type {
  AppSettings,
  FfmpegStatus,
  InstallResult,
  Job,
  JobUpdate,
  Preset,
  UpdateInfo,
  UpdateProgress,
  VideoPreview,
} from '../types'

/**
 * Typed wrappers around the Tauri commands implemented in src-tauri.
 * Keep this file in sync with the Rust command signatures.
 */
export const api = {
  detectFfmpeg: () => invoke<FfmpegStatus>('detect_ffmpeg'),

  /** Force a fresh FFmpeg/FFprobe + hardware-encoder detection pass. */
  redetectFfmpeg: () => invoke<FfmpegStatus>('redetect_ffmpeg'),

  enqueueFiles: (paths: string[], preset: Preset) =>
    invoke<Job[]>('enqueue_files', { paths, preset }),

  /**
   * Start the workers of freshly enqueued jobs. Must be called after the
   * returned jobs of `enqueueFiles` were added to the store, so no job event
   * can ever outrun the UI (the backend only starts what is registered).
   */
  startJobs: (ids: string[]) => invoke<void>('start_jobs', { ids }),

  /** Starts the byte copy of Android `content://` imports (no-op on desktop)
   *  — call it only after the returned cards were added to the store. */
  beginImports: (ids: string[]) => invoke<void>('begin_imports', { ids }),

  /** Update preset on all unstarted (ready/importing) jobs. */
  setReadyPreset: (preset: Preset) => invoke<void>('set_ready_preset', { preset }),

  /** True only in headless packaged smoke tests (`DROPSHRINK_SMOKE_AUTOSTART=1`). */
  shouldAutostart: () => invoke<boolean>('should_autostart'),

  /** Files the OS handed to the app ("Open with") that are not queued yet. */
  takePendingOpen: () => invoke<string[]>('take_pending_open'),

  cancelJob: (id: string) => invoke<void>('cancel_job', { id }),

  retryJob: (id: string) => invoke<Job | null>('retry_job', { id }),

  /**
   * Remove a finished (done/error/canceled) job from the backend registry so
   * its memory is freed as well — the frontend list and the Rust-side map
   * stay in sync. Refused for jobs that are still queued/probing/processing.
   */
  removeJob: (id: string) => invoke<void>('remove_job', { id }),

  /** Remove every finished job from the backend registry. Returns the count. */
  clearFinishedJobs: () => invoke<number>('clear_finished_jobs'),

  getSettings: () => invoke<AppSettings>('get_settings'),

  updateSettings: (settings: AppSettings) =>
    invoke<void>('update_settings', { settings }),

  getDefaultOutputDir: () => invoke<string>('get_default_output_dir'),

  getAppVersion: () => invoke<string>('get_app_version'),

  checkForUpdate: () => invoke<UpdateInfo | null>('check_for_update'),

  downloadAndInstallUpdate: (assetUrl: string, assetName: string) =>
    invoke<InstallResult>('download_and_install_update', { assetUrl, assetName }),

  revealPath: (path: string) => invoke<void>('reveal_path', { path }),

  /** Save a compressed output file to a user-chosen content:// URI on Android. */
  saveOutputToUri: (sourcePath: string, destUri: string) =>
    invoke<void>('save_output_to_uri', { sourcePath, destUri }),

  /** Copy a compressed output file to a user-chosen filesystem path on desktop. */
  saveOutputToPath: (sourcePath: string, destPath: string) =>
    invoke<void>('save_output_to_path', { sourcePath, destPath }),

  /** Verify preview files exist/are readable and grant asset-protocol access. */
  preparePreview: (input: string, output: string | null) =>
    invoke<void>('prepare_preview', { input, output: output ?? null }),

  /** Extract first/middle frames of a video (and its output) for diffing. */
  videoPreview: (input: string, output: string | null) =>
    invoke<VideoPreview>('video_preview', { input, output: output ?? null }),
}

/** Subscribe to live job progress updates emitted by the Rust backend. */
export function listenJobUpdate(
  handler: (update: JobUpdate) => void,
): Promise<() => void> {
  return listen<JobUpdate>('job-update', (event) => handler(event.payload))
}

/** Fires when the OS hands new files to the running app. */
export function listenOpenFilesPending(handler: () => void): Promise<() => void> {
  return listen('open-files-pending', () => handler())
}

/** Subscribe to live download progress events from the in-app updater. */
export function listenUpdateProgress(
  handler: (progress: UpdateProgress) => void,
): Promise<() => void> {
  return listen<UpdateProgress>('update-progress', (event) => handler(event.payload))
}

export interface AndroidBridge {
  getSystemTheme?: () => string
  setResolvedTheme?: (theme: string) => void
  pickSaveFolder?: () => void
  autoSaveFile?: (
    cachePath: string,
    fileName: string,
    mimeType: string,
    treeUri: string,
  ) => string
  saveToDownloads?: (cachePath: string, fileName: string, mimeType: string) => string
  registerPreviewVideo?: (filePath: string) => string
  installApk?: (apkPath: string) => string
}

export function formatOutputDirLabel(dir: string): string {
  if (!dir.startsWith('content://')) return dir
  try {
    const decoded = decodeURIComponent(dir)
    const treeMarker = '/tree/'
    const idx = decoded.indexOf(treeMarker)
    if (idx === -1) return dir
    const docId = decoded.slice(idx + treeMarker.length).split('/')[0]
    const colon = docId.indexOf(':')
    return colon >= 0 && colon + 1 < docId.length ? docId.slice(colon + 1) : docId
  } catch {
    return dir
  }
}

export function getAndroidBridge(): AndroidBridge | null {
  if (typeof window === 'undefined') return null
  const b = (window as unknown as { __DROPSHRINK_ANDROID__?: AndroidBridge })
    .__DROPSHRINK_ANDROID__
  return b ?? null
}

export function mimeTypeForFile(fileName: string): string {
  switch (fileExtension(fileName)) {
    case 'mp4':
    case 'm4v':
      return 'video/mp4'
    case 'webm':
      return 'video/webm'
    case 'mkv':
      return 'video/x-matroska'
    case 'mov':
      return 'video/quicktime'
    case 'avi':
      return 'video/x-msvideo'
    case 'jpg':
    case 'jpeg':
      return 'image/jpeg'
    case 'png':
      return 'image/png'
    case 'webp':
      return 'image/webp'
    case 'gif':
      return 'image/gif'
    case 'avif':
      return 'image/avif'
    default:
      return 'application/octet-stream'
  }
}

export const VIDEO_EXTENSIONS = [
  'mp4',
  'mkv',
  'mov',
  'webm',
  'm4v',
  'avi',
  'wmv',
  'flv',
  'ts',
  'mpg',
  'mpeg',
  '3gp',
]

export const IMAGE_EXTENSIONS = [
  'jpg',
  'jpeg',
  'png',
  'webp',
  'bmp',
  'tif',
  'tiff',
  'gif',
  'avif',
]

export const ALL_SUPPORTED_EXTENSIONS = [
  ...VIDEO_EXTENSIONS,
  ...IMAGE_EXTENSIONS,
]

export function isMobilePlatform(): boolean {
  if (typeof navigator === 'undefined') return false
  return /Android|iPhone|iPad|iPod/i.test(navigator.userAgent)
}

export function fileExtension(path: string): string {
  const name = path.split(/[\\/]/).pop() ?? ''
  const dot = name.lastIndexOf('.')
  return dot === -1 ? '' : name.slice(dot + 1).toLowerCase()
}
