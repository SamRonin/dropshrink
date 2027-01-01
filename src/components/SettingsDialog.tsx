import { useEffect, useState } from 'react'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { FolderOpen, RefreshCw, RotateCcw, Zap } from 'lucide-react'

import type { AppSettings, AudioCodec, ThemeMode, WebCodec } from '../types'
import { BottomSheet } from './BottomSheet'
import {
  api,
  formatOutputDirLabel,
  getAndroidBridge,
  isMobilePlatform,
} from '../lib/tauri'
import { translateBackendError } from '../lib/jobActions'
import { formatNumber } from '../lib/format'
import { useI18n, type Lang } from '../i18n'
import { useAppStore } from '../store/useAppStore'

const MAX_CONCURRENT_RANGE = 8

const CODEC_OPTIONS: Array<{ id: WebCodec; labelKey: string }> = [
  { id: 'h264', labelKey: 'settings.webCodec.h264' },
  { id: 'h265', labelKey: 'settings.webCodec.h265' },
  { id: 'vp9', labelKey: 'settings.webCodec.vp9' },
  { id: 'vp8', labelKey: 'settings.webCodec.vp8' },
  { id: 'av1', labelKey: 'settings.webCodec.av1' },
  { id: 'mpeg4', labelKey: 'settings.webCodec.mpeg4' },
]

const AUDIO_CODEC_OPTIONS: Array<{ id: AudioCodec; labelKey: string }> = [
  { id: 'auto', labelKey: 'settings.audioCodec.auto' },
  { id: 'aac', labelKey: 'settings.audioCodec.aac' },
  { id: 'mp3', labelKey: 'settings.audioCodec.mp3' },
  { id: 'opus', labelKey: 'settings.audioCodec.opus' },
  { id: 'vorbis', labelKey: 'settings.audioCodec.vorbis' },
  { id: 'flac', labelKey: 'settings.audioCodec.flac' },
]

const THEME_LABEL_KEYS: Record<ThemeMode, string> = {
  dark: 'settings.theme.dark',
  light: 'settings.theme.light',
  system: 'settings.theme.system',
}

const LANGUAGE_OPTIONS: Array<{ id: Lang; label: string }> = [
  { id: 'fa', label: 'فارسی' },
  { id: 'en', label: 'English' },
  { id: 'ar', label: 'العربية' },
  { id: 'es', label: 'Español' },
  { id: 'fr', label: 'Français' },
  { id: 'de', label: 'Deutsch' },
  { id: 'tr', label: 'Türkçe' },
  { id: 'ru', label: 'Русский' },
  { id: 'zh', label: '简体中文' },
]

const DEFAULT_SETTINGS: AppSettings = {
  maxConcurrent: 2,
  webCodec: 'h264',
  audioCodec: 'auto',
  autoSave: true,
  outputDir: null,
  stripMetadata: true,
  hwAccel: true,
  ffmpegDir: null,
  theme: 'dark',
  qualityMode: 'preset',
  quality: 70,
  targetSizeMb: null,
  resizeWidth: null,
  resizeHeight: null,
  keepAspect: true,
}

export function SettingsDialog() {
  const { t, lang, setLang } = useI18n()
  const settingsOpen = useAppStore((s) => s.settingsOpen)
  const setSettingsOpen = useAppStore((s) => s.setSettingsOpen)
  const settings = useAppStore((s) => s.settings)
  const setSettings = useAppStore((s) => s.setSettings)
  const setThemePreview = useAppStore((s) => s.setThemePreview)
  const setFfmpeg = useAppStore((s) => s.setFfmpeg)
  const ffmpeg = useAppStore((s) => s.ffmpeg)
  const resourcePolicy = useAppStore((s) => s.resourcePolicy)
  const appVersion = useAppStore((s) => s.appVersion)
  const defaultOutputDir = useAppStore((s) => s.defaultOutputDir)
  const setUpdateInfo = useAppStore((s) => s.setUpdateInfo)
  const setUpdateModalOpen = useAppStore((s) => s.setUpdateModalOpen)
  const toast = useAppStore((s) => s.toast)

  const [draft, setDraft] = useState<AppSettings | null>(null)
  const [checkingUpdate, setCheckingUpdate] = useState(false)
  const [saving, setSaving] = useState(false)
  const isMobile = isMobilePlatform()

  const checkUpdates = async () => {
    setCheckingUpdate(true)
    try {
      const info = await api.checkForUpdate()
      if (info) {
        setUpdateInfo(info)
        setSettingsOpen(false)
        setUpdateModalOpen(true)
      } else {
        toast('success', t('settings.upToDate'))
      }
    } catch {
      toast('error', t('settings.updateFailed'))
    } finally {
      setCheckingUpdate(false)
    }
  }

  // Re-seed the draft from the store every time the dialog opens.
  useEffect(() => {
    if (settingsOpen) {
      setDraft(settings ?? DEFAULT_SETTINGS)
    }
  }, [settingsOpen, settings])

  // Receive SAF folder selections returned from Android's native OpenDocumentTree picker.
  useEffect(() => {
    const onFolderPicked = (event: Event) => {
      const detail = (event as CustomEvent<{ uri?: string; label?: string }>).detail
      if (detail?.uri) {
        setDraft((current) =>
          current ? { ...current, outputDir: detail.uri ?? null } : current,
        )
      }
    }
    window.addEventListener('dropshrink:android-folder-picked', onFolderPicked)
    return () => window.removeEventListener('dropshrink:android-folder-picked', onFolderPicked)
  }, [])

  const pickOutputDir = async () => {
    const bridge = getAndroidBridge()
    if (typeof bridge?.pickSaveFolder === 'function') {
      try {
        // Call directly on the bridge object: detaching a WebView
        // @JavascriptInterface method loses `this` and throws Illegal invocation.
        bridge.pickSaveFolder()
      } catch (err) {
        toast('error', String(err))
      }
      return
    }
    try {
      const result = await openDialog({ directory: true })
      if (typeof result === 'string') {
        setDraft((current) =>
          current ? { ...current, outputDir: result } : current,
        )
      }
      // Canceled (null) → keep the previous value.
    } catch (err) {
      toast('error', String(err))
    }
  }

  const pickFfmpegDir = async () => {
    try {
      const result = await openDialog({ directory: true })
      if (typeof result === 'string') {
        setDraft((current) =>
          current ? { ...current, ffmpegDir: result } : current,
        )
      }
      // Canceled (null) → keep the previous value.
    } catch (err) {
      toast('error', String(err))
    }
  }

  const save = async () => {
    if (!draft || saving) return
    const unchanged =
      settings != null && JSON.stringify(draft) === JSON.stringify(settings)
    if (unchanged) {
      setSettingsOpen(false)
      return
    }
    setSaving(true)
    try {
      const previousDir = settings?.ffmpegDir ?? null
      await api.updateSettings(draft)
      setSettings(draft)
      if ((draft.ffmpegDir ?? null) !== previousDir) {
        try {
          const status = await api.redetectFfmpeg()
          setFfmpeg(status)
        } catch {
          /* keep the previous engine status */
        }
      }
      toast('success', t('toast.settingsSaved'))
      setSettingsOpen(false)
    } catch (err) {
      toast('error', translateBackendError(String(err), t))
    } finally {
      setSaving(false)
    }
  }

  const footer = (
    <div className="flex items-center justify-end gap-2">
      <button
        type="button"
        onClick={() => setSettingsOpen(false)}
        className="rounded-xl px-4 py-2 text-sm text-zinc-400 transition-colors hover:text-zinc-200"
      >
        {t('settings.cancel')}
      </button>
      <button
        type="button"
        disabled={saving}
        onClick={() => void save()}
        className="rounded-xl bg-accent-500 px-4 py-2 text-sm font-semibold text-zinc-950 transition-all hover:bg-accent-400 active:scale-95 disabled:opacity-60"
      >
        {t('settings.save')}
      </button>
    </div>
  )

  return (
    <BottomSheet
      id="settings-dialog"
      open={Boolean(settingsOpen && draft)}
      title={t('settings.title')}
      onClose={() => setSettingsOpen(false)}
      footer={footer}
    >
      {draft && (
        <div className="flex flex-col gap-5">
              {/* Max concurrent jobs */}
              <div>
                <div className="flex items-center justify-between gap-3">
                  <label
                    htmlFor="ds-max-concurrent"
                    className="text-sm font-medium text-zinc-200"
                  >
                    {t('settings.maxConcurrent')}
                  </label>
                  <span className="rounded-full bg-accent-400/10 px-2.5 py-0.5 text-xs font-semibold text-accent-300">
                    {formatNumber(draft.maxConcurrent, lang)}
                  </span>
                </div>
                <input
                  id="ds-max-concurrent"
                  type="range"
                  min={1}
                  max={MAX_CONCURRENT_RANGE}
                  step={1}
                  value={draft.maxConcurrent}
                  onChange={(event) =>
                    setDraft((current) =>
                      current
                        ? { ...current, maxConcurrent: Number(event.target.value) }
                        : current,
                    )
                  }
                  className="mt-3 w-full cursor-pointer accent-accent-500"
                />
                <p className="mt-1.5 text-xs text-zinc-500">
                  {t('settings.maxConcurrentHint')}
                </p>
              </div>

              {/* Colour theme */}
              <div>
                <p className="text-sm font-medium text-zinc-200">
                  {t('settings.theme')}
                </p>
                <div className="mt-2 grid grid-cols-3 gap-2">
                  {(Object.keys(THEME_LABEL_KEYS) as ThemeMode[]).map((mode) => {
                    const selected = draft.theme === mode
                    return (
                      <button
                        key={mode}
                        type="button"
                        aria-pressed={selected}
                        onClick={() => {
                          setDraft((current) =>
                            current ? { ...current, theme: mode } : current,
                          )
                          setThemePreview(mode)
                        }}
                        className={`inline-flex h-9 items-center justify-center rounded-xl border px-3 text-xs font-medium transition-colors ${
                          selected
                            ? 'border-accent-400/60 bg-accent-400/10 text-accent-200'
                            : 'border-overlay/[0.06] bg-ink-900 text-zinc-400 hover:border-overlay/15 hover:text-zinc-200'
                        }`}
                      >
                        {t(THEME_LABEL_KEYS[mode])}
                      </button>
                    )
                  })}
                </div>
                <p className="mt-1.5 text-xs text-zinc-500">
                  {t('settings.themeHint')}
                </p>
              </div>

              {/* Language */}
              <div>
                <p className="text-sm font-medium text-zinc-200">
                  {t('settings.language')}
                </p>
                <div
                  role="group"
                  aria-label={t('settings.language')}
                  className="mt-2 grid grid-cols-3 gap-2"
                >
                  {LANGUAGE_OPTIONS.map((option) => {
                    const selected = lang === option.id
                    return (
                      <button
                        key={option.id}
                        type="button"
                        aria-pressed={selected}
                        onClick={() => setLang(option.id)}
                        className={`inline-flex h-9 items-center justify-center rounded-xl border px-3 text-xs font-medium ${
                          selected
                            ? 'border-accent-400/60 bg-accent-400/10 text-accent-200'
                            : 'border-overlay/[0.06] bg-ink-900 text-zinc-400 hover:border-overlay/15 hover:text-zinc-200'
                        }`}
                      >
                        {option.label}
                      </button>
                    )
                  })}
                </div>
                <p className="mt-1.5 text-xs text-zinc-500">
                  {t('settings.languageHint')}
                </p>
              </div>

              {/* Video codec */}
              <div>
                <p className="text-sm font-medium text-zinc-200">
                  {t('settings.webCodec')}
                </p>
                <div className="mt-2 grid grid-cols-2 gap-2 sm:grid-cols-3">
                  {CODEC_OPTIONS.map(({ id: codec, labelKey }) => {
                    const selected = draft.webCodec === codec
                    return (
                      <button
                        key={codec}
                        type="button"
                        aria-pressed={selected}
                        onClick={() =>
                          setDraft((current) =>
                            current ? { ...current, webCodec: codec } : current,
                          )
                        }
                        className={`inline-flex h-9 items-center justify-center rounded-xl border px-2 text-xs font-medium transition-colors ${
                          selected
                            ? 'border-accent-400/60 bg-accent-400/10 text-accent-200'
                            : 'border-overlay/[0.06] bg-ink-900 text-zinc-400 hover:border-overlay/15 hover:text-zinc-200'
                        }`}
                      >
                        {t(labelKey)}
                      </button>
                    )
                  })}
                </div>
                <p className="mt-1.5 text-xs text-zinc-500">
                  {t('settings.webCodecHint')}
                </p>
              </div>

              {/* Audio codec */}
              <div>
                <p className="text-sm font-medium text-zinc-200">
                  {t('settings.audioCodec')}
                </p>
                <div className="mt-2 grid grid-cols-3 gap-2">
                  {AUDIO_CODEC_OPTIONS.map(({ id: codec, labelKey }) => {
                    const selected = draft.audioCodec === codec
                    return (
                      <button
                        key={codec}
                        type="button"
                        aria-pressed={selected}
                        onClick={() =>
                          setDraft((current) =>
                            current ? { ...current, audioCodec: codec } : current,
                          )
                        }
                        className={`inline-flex h-9 items-center justify-center rounded-xl border px-2 text-xs font-medium transition-colors ${
                          selected
                            ? 'border-accent-400/60 bg-accent-400/10 text-accent-200'
                            : 'border-overlay/[0.06] bg-ink-900 text-zinc-400 hover:border-overlay/15 hover:text-zinc-200'
                        }`}
                      >
                        {t(labelKey)}
                      </button>
                    )
                  })}
                </div>
                <p className="mt-1.5 text-xs text-zinc-500">
                  {t('settings.audioCodecHint')}
                </p>
              </div>

              {/* Auto-save toggle */}
              <div className="flex items-center justify-between gap-4">
                <div className="min-w-0">
                  <p className="text-sm font-medium text-zinc-200">
                    {t('settings.autoSave')}
                  </p>
                  <p className="mt-0.5 text-xs leading-relaxed text-zinc-500">
                    {t('settings.autoSaveHint')}
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={draft.autoSave}
                  aria-label={t('settings.autoSave')}
                  onClick={() =>
                    setDraft((current) =>
                      current ? { ...current, autoSave: !current.autoSave } : current,
                    )
                  }
                  className={`relative h-6 w-10 shrink-0 rounded-full transition-colors ${
                    draft.autoSave ? 'bg-accent-500' : 'bg-overlay/10'
                  }`}
                >
                  <span
                    className={`absolute top-0.5 start-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                      draft.autoSave
                        ? 'translate-x-4 rtl:-translate-x-4'
                        : 'translate-x-0'
                    }`}
                  />
                </button>
              </div>

              {/* Output directory */}
              {draft.autoSave && (
                <div>
                  <p className="text-sm font-medium text-zinc-200">
                    {t('settings.outputDir')}
                  </p>
                  <div className="mt-2 flex items-center gap-2">
                    <p
                      dir="ltr"
                      className="min-w-0 flex-1 truncate rounded-lg bg-ink-900 px-3 py-2 font-mono text-xs text-zinc-400"
                    >
                      {draft.outputDir
                        ? formatOutputDirLabel(draft.outputDir)
                        : (defaultOutputDir ?? t('settings.outputDirAuto'))}
                    </p>
                    <button
                      type="button"
                      onClick={() => void pickOutputDir()}
                      className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-lg bg-overlay/5 px-3 text-xs font-medium text-zinc-200 transition-colors hover:bg-overlay/10"
                    >
                      <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                      {t('settings.outputDirPick')}
                    </button>
                    {draft.outputDir && (
                      <button
                        type="button"
                        onClick={() =>
                          setDraft((current) =>
                            current ? { ...current, outputDir: null } : current,
                          )
                        }
                        title={t('settings.outputDirReset')}
                        aria-label={t('settings.outputDirReset')}
                        className="icon-btn shrink-0"
                      >
                        <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                    )}
                  </div>
                  <p className="mt-1.5 text-xs text-zinc-500">
                    {t('settings.outputDirHint')}
                  </p>
                </div>
              )}

              {/* Strip metadata switch */}
              <div className="flex items-center justify-between gap-4">
                <div className="min-w-0">
                  <p className="text-sm font-medium text-zinc-200">
                    {t('settings.stripMetadata')}
                  </p>
                  <p className="mt-0.5 text-xs leading-relaxed text-zinc-500">
                    {t('settings.stripMetadataHint')}
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={draft.stripMetadata}
                  aria-label={t('settings.stripMetadata')}
                  onClick={() =>
                    setDraft((current) =>
                      current
                        ? { ...current, stripMetadata: !current.stripMetadata }
                        : current,
                    )
                  }
                  className={`relative h-6 w-10 shrink-0 rounded-full transition-colors ${
                    draft.stripMetadata ? 'bg-accent-500' : 'bg-overlay/10'
                  }`}
                >
                  <span
                    className={`absolute top-0.5 start-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                      draft.stripMetadata
                        ? 'translate-x-4 rtl:-translate-x-4'
                        : 'translate-x-0'
                    }`}
                  />
                </button>
              </div>

              {/* Hardware acceleration switch */}
              <div className="flex items-start justify-between gap-4">
                <div className="min-w-0">
                  <p className="flex items-center gap-1.5 text-sm font-medium text-zinc-200">
                    <Zap className="h-3.5 w-3.5 text-accent-300" aria-hidden="true" />
                    {t('settings.hwAccel')}
                  </p>
                  <p className="mt-0.5 text-xs leading-relaxed text-zinc-500">
                    {t('settings.hwAccelHint')}
                  </p>
                  <p
                    className={`mt-1.5 text-xs leading-relaxed ${
                      ffmpeg?.hwAccel.available ? 'text-emerald-300/80' : 'text-amber-300/80'
                    }`}
                  >
                    {ffmpeg?.hwAccel.available
                      ? t('settings.hwAccel.encoders', {
                          list: ffmpeg.hwAccel.encoders.join(', '),
                        })
                      : t('settings.hwAccel.unavailable')}
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={draft.hwAccel}
                  aria-label={t('settings.hwAccel')}
                  onClick={() =>
                    setDraft((current) =>
                      current ? { ...current, hwAccel: !current.hwAccel } : current,
                    )
                  }
                  className={`relative mt-0.5 h-6 w-10 shrink-0 rounded-full transition-colors ${
                    draft.hwAccel ? 'bg-accent-500' : 'bg-overlay/10'
                  }`}
                >
                  <span
                    className={`absolute top-0.5 start-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                      draft.hwAccel ? 'translate-x-4 rtl:-translate-x-4' : 'translate-x-0'
                    }`}
                  />
                </button>
              </div>

              {/* Custom FFmpeg folder (desktop only — Android always uses bundled native FFmpeg) */}
              {!isMobile && (
                <div>
                  <p className="text-sm font-medium text-zinc-200">
                    {t('settings.ffmpegDir')}
                  </p>
                  <div className="mt-2 flex items-center gap-2">
                    <p
                      dir="ltr"
                      className="min-w-0 flex-1 truncate rounded-lg bg-ink-900 px-3 py-2 font-mono text-xs text-zinc-400"
                    >
                      {draft.ffmpegDir ?? t('settings.ffmpegDirAuto')}
                    </p>
                    <button
                      type="button"
                      onClick={() => void pickFfmpegDir()}
                      className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-lg bg-overlay/5 px-3 text-xs font-medium text-zinc-200 transition-colors hover:bg-overlay/10"
                    >
                      <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                      {t('settings.outputDirPick')}
                    </button>
                  </div>
                  <p className="mt-1.5 text-xs text-zinc-500">
                    {t('settings.ffmpegDirHint')}
                  </p>
                </div>
              )}

              {/* Device resource budget readout */}
              {resourcePolicy && (
                <div className="rounded-xl border border-overlay/[0.05] bg-ink-900 px-3 py-2.5 text-xs text-zinc-400">
                  <p className="font-medium text-zinc-200">{t('settings.resources')}</p>
                  <p className="mt-1 leading-relaxed">
                    {t('settings.resourcesDetail', {
                      cores: formatNumber(resourcePolicy.cpuCores, lang),
                      threads:
                        resourcePolicy.ffmpegThreads === 0
                          ? t('settings.threadsAuto')
                          : formatNumber(resourcePolicy.ffmpegThreads, lang),
                      maxJobs: formatNumber(resourcePolicy.effectiveMaxConcurrent, lang),
                    })}
                  </p>
                </div>
              )}

              {/* App version & update check */}
              <div className="flex items-center justify-between gap-3 border-t border-overlay/[0.06] pt-4">
                <div>
                  <p className="text-sm font-medium text-zinc-200">
                    {t('settings.version')}
                  </p>
                  <p dir="ltr" className="mt-0.5 font-mono text-xs text-zinc-400">
                    v{appVersion ?? '0.9.0'}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={checkingUpdate}
                  onClick={() => void checkUpdates()}
                  className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-lg bg-overlay/5 px-3 text-xs font-medium text-zinc-200 transition-colors hover:bg-overlay/10 disabled:opacity-60"
                >
                  <RefreshCw
                    className={`h-3.5 w-3.5 ${checkingUpdate ? 'animate-spin' : ''}`}
                    aria-hidden="true"
                  />
                  {checkingUpdate ? t('settings.checkingUpdate') : t('settings.checkUpdate')}
                </button>
              </div>
        </div>
      )}
    </BottomSheet>
  )
}
