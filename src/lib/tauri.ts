import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

import type {
  AppSettings,
  FfmpegStatus,
  InstallResult,
  Job,
  JobKind,
  JobMode,
  JobUpdate,
  Preset,
  RecoveryJobEntry,
  ResourcePolicy,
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

  redetectFfmpeg: () => invoke<FfmpegStatus>('redetect_ffmpeg'),

  enqueueFiles: (
    paths: string[],
    preset: Preset,
    mode: JobMode = 'compress',
    targetFormat: string | null = null,
  ) =>
    invoke<Job[]>('enqueue_files', {
      paths,
      preset,
      mode,
      targetFormat,
    }),

  startJobs: (ids: string[]) => invoke<void>('start_jobs', { ids }),

  beginImports: (ids: string[]) => invoke<void>('begin_imports', { ids }),

  getJobs: () => invoke<Job[]>('get_jobs'),

  getResourceStatus: () => invoke<ResourcePolicy>('get_resource_status'),

  setQueuePaused: (paused: boolean) => invoke<void>('set_queue_paused', { paused }),

  getQueuePaused: () => invoke<boolean>('get_queue_paused'),

  takeRecoveryJobs: () => invoke<RecoveryJobEntry[]>('take_recovery_jobs'),

  setReadyPreset: (preset: Preset) => invoke<void>('set_ready_preset', { preset }),

  setReadyConfig: (preset: Preset, mode: JobMode, targetFormat: string | null) =>
    invoke<void>('set_ready_config', { preset, mode, targetFormat }),

  setUiLang: (lang: 'fa' | 'en' | 'ar' | 'es' | 'fr' | 'de' | 'tr' | 'ru' | 'zh') =>
    invoke<void>('set_ui_lang', { lang }),

  shouldAutostart: () => invoke<boolean>('should_autostart'),

  takePendingOpen: () => invoke<string[]>('take_pending_open'),

  cancelJob: (id: string) => invoke<void>('cancel_job', { id }),

  retryJob: (id: string) => invoke<Job | null>('retry_job', { id }),

  removeJob: (id: string) => invoke<void>('remove_job', { id }),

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

  saveOutputToUri: (sourcePath: string, destUri: string) =>
    invoke<void>('save_output_to_uri', { sourcePath, destUri }),

  saveOutputToPath: (sourcePath: string, destPath: string) =>
    invoke<void>('save_output_to_path', { sourcePath, destPath }),

  getThumbnail: (path: string, kind: JobKind) =>
    invoke<string>('get_thumbnail', { path, kind }),

  preparePreview: (input: string, output: string | null) =>
    invoke<void>('prepare_preview', { input, output: output ?? null }),

  videoPreview: (input: string, output: string | null) =>
    invoke<VideoPreview>('video_preview', { input, output: output ?? null }),

  cancelPreview: () => invoke<void>('cancel_preview'),
}

export function listenJobUpdate(
  handler: (update: JobUpdate) => void,
): Promise<() => void> {
  return listen<JobUpdate>('job-update', (event) => handler(event.payload))
}

export function listenOpenFilesPending(handler: () => void): Promise<() => void> {
  return listen('open-files-pending', () => handler())
}

export function listenUpdateProgress(
  handler: (progress: UpdateProgress) => void,
): Promise<() => void> {
  return listen<UpdateProgress>('update-progress', (event) => handler(event.payload))
}

export interface AndroidBridge {
  getSystemTheme?: () => string
  setResolvedTheme?: (theme: string) => void
  startCompressionService?: () => void
  pickSaveFolder?: () => void
  autoSaveFile?: (
    cachePath: string,
    fileName: string,
    mimeType: string,
    treeUri: string,
  ) => string
  saveToDownloads?: (cachePath: string, fileName: string, mimeType: string) => string
  registerPreviewVideo?: (filePath: string) => string
  clearPreviewVideos?: () => void
  shareFile?: (cachePath: string, fileName: string) => string
  installApk?: (apkPath: string) => string
}

export function startAndroidServiceIfAvailable(): void {
  try {
    getAndroidBridge()?.startCompressionService?.()
  } catch {
    /* ignore outside Android */
  }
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

export function isOfficialReleaseUrl(url: string): boolean {
  return url.startsWith('https://github.com/SamRonin/dropshrink/releases/')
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
    case 'wmv':
      return 'video/x-ms-wmv'
    case 'flv':
      return 'video/x-flv'
    case 'ts':
      return 'video/mp2t'
    case 'mpg':
    case 'mpeg':
      return 'video/mpeg'
    case '3gp':
      return 'video/3gpp'
    case 'ogv':
      return 'video/ogg'
    case 'jpg':
    case 'jpeg':
      return 'image/jpeg'
    case 'png':
      return 'image/png'
    case 'webp':
      return 'image/webp'
    case 'gif':
      return 'image/gif'
    case 'bmp':
      return 'image/bmp'
    case 'tif':
    case 'tiff':
      return 'image/tiff'
    case 'avif':
      return 'image/avif'
    case 'heic':
    case 'heif':
      return 'image/heic'
    case 'ico':
      return 'image/x-icon'
    case 'tga':
      return 'image/x-tga'
    case 'mp3':
      return 'audio/mpeg'
    case 'm4a':
      return 'audio/mp4'
    case 'aac':
      return 'audio/aac'
    case 'ogg':
      return 'audio/ogg'
    case 'opus':
      return 'audio/opus'
    case 'flac':
      return 'audio/flac'
    case 'wav':
      return 'audio/wav'
    case 'wma':
      return 'audio/x-ms-wma'
    case 'ac3':
      return 'audio/ac3'
    case 'aiff':
      return 'audio/aiff'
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
  'ogv',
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
  'heic',
  'heif',
  'ico',
  'tga',
  'ppm',
]

export const AUDIO_EXTENSIONS = [
  'mp3',
  'm4a',
  'aac',
  'ogg',
  'opus',
  'flac',
  'wav',
  'wma',
  'ac3',
  'aiff',
]

export const CONVERT_IMAGE_TARGETS = [
  'jpg',
  'png',
  'webp',
  'gif',
  'bmp',
  'tiff',
  'avif',
  'ico',
  'tga',
  'ppm',
]

export const ALL_SUPPORTED_EXTENSIONS = [
  ...VIDEO_EXTENSIONS,
  ...IMAGE_EXTENSIONS,
  ...AUDIO_EXTENSIONS,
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
