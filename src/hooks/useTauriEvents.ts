import { useEffect, useRef } from 'react'

import {
  api,
  listenJobUpdate,
  listenOpenFilesPending,
  startAndroidServiceIfAvailable,
} from '../lib/tauri'
import { translateBackendError } from '../lib/jobActions'
import { formatNumber } from '../lib/format'
import { useAppStore } from '../store/useAppStore'
import { useI18n } from '../i18n'

/**
 * Single bridge between the Tauri backend and the zustand store.
 * On mount: reconnect to any live background jobs (`getJobs`), load persisted
 * settings, detect FFmpeg, sync UI language, and listen for `job-update` events.
 * Android auto-save runs natively inside Rust + CompressionService so it keeps
 * working even when the Activity/WebView is destroyed or swiped away.
 */
export function useTauriEvents(): void {
  const { t, lang } = useI18n()
  const tRef = useRef(t)
  const langRef = useRef(lang)

  useEffect(() => {
    tRef.current = t
    langRef.current = lang
  }, [t, lang])

  useEffect(() => {
    let active = true
    const {
      setSettings,
      setFfmpeg,
      setAppVersion,
      setDefaultOutputDir,
      setUpdateInfo,
      setUpdateModalOpen,
      replaceJobs,
      applyUpdate,
      toast,
    } = useAppStore.getState()

    // Sync active language to Rust/Android notifications right away.
    void api.setUiLang(langRef.current).catch(() => undefined)

    // Reconnect to any active/completed jobs surviving in the background service.
    api
      .getJobs()
      .then((existing) => {
        if (active && existing.length > 0) replaceJobs(existing)
      })
      .catch(() => undefined)

    api
      .getAppVersion()
      .then((ver) => {
        if (active) setAppVersion(ver)
      })
      .catch(() => undefined)

    api
      .getDefaultOutputDir()
      .then((dir) => {
        if (active) setDefaultOutputDir(dir)
      })
      .catch(() => undefined)

    api
      .getSettings()
      .then((settings) => {
        if (active) setSettings(settings)
      })
      .catch((err: unknown) => {
        console.error('[dropshrink] get_settings failed:', err)
      })

    const updateTimer = window.setTimeout(() => {
      if (!active) return
      api
        .checkForUpdate()
        .then((info) => {
          if (active && info) {
            setUpdateInfo(info)
            setUpdateModalOpen(true)
          }
        })
        .catch(() => undefined)
    }, 2500)

    api
      .detectFfmpeg()
      .then((status) => {
        if (active) setFfmpeg(status)
      })
      .catch((err: unknown) => {
        console.error('[dropshrink] detect_ffmpeg failed:', err)
        if (active) toast('error', tRef.current('ffmpeg.missing.toast'))
      })

    const drainOpenFiles = () => {
      api
        .takePendingOpen()
        .then((paths) => {
          if (!active || paths.length === 0) return
          const store = useAppStore.getState()
          return api
            .enqueueFiles(
              paths,
              store.preset,
              store.mode,
              store.mode === 'convert' ? store.targetFormat : null,
            )
            .then((newJobs) => {
              return api
                .shouldAutostart()
                .catch(() => false)
                .then((autostart) => {
                  if (!active) return
                  store.addJobs(newJobs)
                  void api.beginImports(
                    newJobs.filter((job) => job.status === 'importing').map((job) => job.id),
                  )
                  if (autostart) {
                    startAndroidServiceIfAvailable()
                    return api.startJobs(newJobs.map((job) => job.id))
                  }
                  store.toast(
                    'success',
                    tRef.current('toast.enqueued', {
                      count: formatNumber(newJobs.length, store.lang),
                    }),
                  )
                })
            })
            .catch((err: unknown) => {
              const message = String(err)
              if (message.includes('ffmpeg_missing')) {
                store.toast('error', tRef.current('error.ffmpeg_missing'))
              } else {
                store.toast('error', translateBackendError(message, tRef.current))
              }
            })
        })
        .catch((err: unknown) => {
          console.error('[dropshrink] take_pending_open failed:', err)
        })
    }

    const unlistenPromise = listenJobUpdate((update) => {
      applyUpdate(update)
    })

    const onAndroidSaveResult = (event: Event) => {
      const detail = (event as CustomEvent<{ ok?: boolean; error?: string; folder?: string }>).detail
      const store = useAppStore.getState()
      if (detail?.ok) {
        store.toast('success', tRef.current('toast.autoSaved'))
      } else if (detail?.error) {
        store.toast('error', detail.error)
      }
    }
    window.addEventListener('dropshrink:android-save-result', onAndroidSaveResult)

    const unlistenOpenPromise = listenOpenFilesPending(drainOpenFiles)
    const onAndroidIntent = () => drainOpenFiles()
    window.addEventListener('dropshrink:android-intent', onAndroidIntent)
    drainOpenFiles()

    return () => {
      active = false
      window.clearTimeout(updateTimer)
      window.removeEventListener('dropshrink:android-intent', onAndroidIntent)
      window.removeEventListener('dropshrink:android-save-result', onAndroidSaveResult)
      unlistenPromise
        .then((unlisten) => unlisten())
        .catch(() => undefined)
      unlistenOpenPromise
        .then((unlisten) => unlisten())
        .catch(() => undefined)
    }
  }, [])
}
