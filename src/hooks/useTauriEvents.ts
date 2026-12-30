import { useEffect, useRef } from 'react'

import type { JobUpdate } from '../types'
import {
  api,
  listenJobUpdate,
  listenOpenFilesPending,
  startAndroidServiceIfAvailable,
} from '../lib/tauri'
import { translateBackendError } from '../lib/jobActions'
import { formatNumber } from '../lib/format'
import { isProgressOnlyUpdate, useAppStore } from '../store/useAppStore'
import { useI18n } from '../i18n'

/** Coalesce pure progress ticks to ~3 Hz so WebView/React stay silky smooth. */
const PROGRESS_FLUSH_MS = 330

/**
 * Single bridge between the Tauri backend and the zustand store.
 * On mount: reconnect to any live background jobs (`getJobs`), load persisted
 * settings, detect FFmpeg, sync UI language, load resource policy & recovery
 * jobs, and listen for `job-update` events with 3 Hz progress coalescing.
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
      setResourcePolicy,
      setQueuePaused,
      setRecoveryJobs,
      setAppVersion,
      setDefaultOutputDir,
      setUpdateInfo,
      setUpdateModalOpen,
      replaceJobs,
      applyUpdate,
      applyProgressBatch,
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
      .getResourceStatus()
      .then((policy) => {
        if (active) setResourcePolicy(policy)
      })
      .catch(() => undefined)

    api
      .getQueuePaused()
      .then((paused) => {
        if (active) setQueuePaused(paused)
      })
      .catch(() => undefined)

    api
      .takeRecoveryJobs()
      .then((recovered) => {
        if (active && recovered.length > 0) setRecoveryJobs(recovered)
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

    // Refresh resource policy / thermal status periodically while jobs exist.
    const resourceTimer = window.setInterval(() => {
      if (!active) return
      if (useAppStore.getState().jobs.length === 0) return
      api
        .getResourceStatus()
        .then((policy) => {
          if (active) setResourcePolicy(policy)
        })
        .catch(() => undefined)
    }, 8000)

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

    // Coalesce high-frequency progress updates in a map and flush at ~3 Hz.
    const pendingProgress = new Map<string, JobUpdate>()
    let flushTimer: number | null = null

    const flushProgress = () => {
      flushTimer = null
      if (!active || pendingProgress.size === 0) return
      const batch = Array.from(pendingProgress.values())
      pendingProgress.clear()
      applyProgressBatch(batch)
    }

    const scheduleFlush = () => {
      if (flushTimer !== null) return
      flushTimer = window.setTimeout(flushProgress, PROGRESS_FLUSH_MS)
    }

    const unlistenPromise = listenJobUpdate((update) => {
      if (isProgressOnlyUpdate(update)) {
        const prev = pendingProgress.get(update.id)
        pendingProgress.set(update.id, prev ? { ...prev, ...update } : update)
        scheduleFlush()
        return
      }
      // Structural update: drop any stale buffered progress for the same job
      // and apply the lifecycle change immediately.
      pendingProgress.delete(update.id)
      applyUpdate(update)
    })

    const onAndroidSaveResult = (event: Event) => {
      const detail = (
        event as CustomEvent<{
          jobId?: string
          generation?: number
          ok?: boolean
          error?: string
          folder?: string
        }>
      ).detail
      const store = useAppStore.getState()
      if (detail?.jobId) {
        store.applyUpdate({
          id: detail.jobId,
          generation: detail.generation,
          saveStatus: detail.ok ? 'saved' : 'error',
        })
      }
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
      window.clearInterval(resourceTimer)
      if (flushTimer !== null) window.clearTimeout(flushTimer)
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
