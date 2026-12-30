/**
 * Shared contract between the React frontend and the Rust (Tauri) backend.
 * The Rust side mirrors these shapes with `#[serde(rename_all = "camelCase")]`.
 */

export type JobMode = 'compress' | 'convert'

export type Preset =
  | 'telegram'
  | 'web'
  | 'balanced'
  | 'high'
  | 'extreme'
  | 'lossless'

export type JobKind = 'video' | 'image' | 'audio'

export type JobStatus =
  | 'importing'
  | 'ready'
  | 'queued'
  | 'probing'
  | 'processing'
  | 'canceling'
  | 'done'
  | 'error'
  | 'canceled'

export interface Job {
  id: string
  inputPath: string
  outputPath: string | null
  fileName: string
  kind: JobKind
  mode: JobMode
  preset: Preset
  targetFormat: string | null
  inputSize: number
  status: JobStatus
  /** 0..100; `null` means indeterminate (e.g. images). */
  progress: number | null
  etaSecs: number | null
  fps: number | null
  kbps: number | null
  outputSize: number | null
  /** Either an i18n error code (`error.*`) or a raw ffmpeg message. */
  error: string | null
  /** Non-fatal note (i18n `warning.*` key), e.g. CPU fallback, output removed. */
  warning: string | null
  /** Attempt counter; bumped on every retry. Events from older attempts are
   *  rejected by the store so a stale worker can never repaint a new run. */
  generation: number
}

/** Payload of the `job-update` event emitted by the Rust backend. */
export interface JobUpdate {
  id: string
  /** Attempt this event belongs to; older generations are ignored. */
  generation?: number
  status?: JobStatus
  progress?: number | null
  etaSecs?: number | null
  fps?: number | null
  kbps?: number | null
  inputSize?: number
  outputPath?: string | null
  outputSize?: number | null
  warning?: string | null
  error?: string | null
}

export type FfmpegSource = 'sidecar' | 'bundled' | 'system' | 'custom' | 'none'

/** Hardware encoders detected (and verified) on this machine. */
export interface HwAccelStatus {
  available: boolean
  encoders: string[]
  vendor: 'nvidia' | 'intel' | 'vaapi' | 'apple' | null
}

export interface FfmpegStatus {
  ffmpegPath: string | null
  ffprobePath: string | null
  version: string | null
  source: FfmpegSource
  hasX265: boolean
  hasVp9: boolean
  hasVp8: boolean
  hasAv1: boolean
  hasMpeg4: boolean
  hasMp3: boolean
  hasOpus: boolean
  hasVorbis: boolean
  hasFlac: boolean
  hasWmav2: boolean
  hasAc3: boolean
  hasAvif: boolean
  av1Encoder: string | null
  hwAccel: HwAccelStatus
}

export type WebCodec = 'h264' | 'h265' | 'vp9' | 'vp8' | 'av1' | 'mpeg4'

export type AudioCodec = 'auto' | 'aac' | 'mp3' | 'opus' | 'vorbis' | 'flac'

export type QualityMode = 'preset' | 'quality' | 'targetsize'

/** `system` follows the operating system's light/dark setting. */
export type ThemeMode = 'dark' | 'light' | 'system'

export interface AppSettings {
  maxConcurrent: number
  webCodec: WebCodec
  audioCodec: AudioCodec
  autoSave: boolean
  outputDir: string | null
  stripMetadata: boolean
  hwAccel: boolean
  ffmpegDir: string | null
  theme: ThemeMode
  qualityMode: QualityMode
  quality: number
  targetSizeMb: number | null
  resizeWidth: number | null
  resizeHeight: number | null
  keepAspect: boolean
}

export interface UpdateInfo {
  version: string
  currentVersion: string
  releaseNotes: string
  releaseUrl: string
  assetName: string | null
  assetUrl: string | null
  assetSize: number | null
  assetSha256: string | null
}

export interface UpdateProgress {
  downloaded: number
  total: number | null
  percent: number | null
}

export interface InstallResult {
  action: 'restarting' | 'opened' | 'android_install'
  path: string
}

/** Frames + dimensions for the video preview & diff modal. */
export interface VideoPreview {
  inputFirst: string
  inputMiddle: string
  outputFirst: string | null
  outputMiddle: string | null
  durationSecs: number | null
  width: number | null
  height: number | null
}
