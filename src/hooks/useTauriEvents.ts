import { useEffect, useRef } from 'react'

import { api, listenJobUpdate, listenOpenFilesPending } from '../lib/tauri'
import { translateBackendError } from '../lib/jobActions'
import { formatNumber } from '../lib/format'
import { useAppStore } from '../store/useAppStore'
import { useI18n } from '../i18n'

/**
 * Single bridge between the Tauri backend and the zustand store.
 * On mount: load persisted settings, detect FFmpeg, then keep the queue
 * in sync via `job-update` events. All handlers are stable — listeners
 * are registered exactly once and never resubscribe on re-render.
 */
export function useTauriEvents(): void {
  const { t } = useI18n()

  // Keep a stable translator reference so the effect below can stay dep-free.
  const tRef = useRef(t)
  useEffect(() => {
    tRef.current = t
  }, [t])

  useEffect(() => {
    let active = true
    // Store actions are created once inside `create()` — grabbing them via
    // getState() keeps this effect dependency-free and the subscription stable.
    const { setSettings, setFfmpeg, applyUpdate, toast } = useAppStore.getState()

    api
      .getSettings()
      .then((settings) => {
        if (active) setSettings(settings)
      })
      .catch((err: unknown) => {
        console.error('[dropshrink] get_settings failed:', err)
      })

    api
      .detectFfmpeg()
      .then((status) => {
        if (active) setFfmpeg(status)
      })
      .catch((err: unknown) => {
        console.error('[dropshrink] detect_ffmpeg failed:', err)
        if (active) toast('error', tRef.current('ffmpeg.missing.toast'))
      })

    // Files passed by the OS ("Open with") are queued with the current preset,
    // exactly like files dropped onto the window.
    const drainOpenFiles = () => {
      api
        .takePendingOpen()
        .then((paths) => {
          if (!active || paths.length === 0) return
          const store = useAppStore.getState()
          return api
            .enqueueFiles(paths, store.preset)
            .then((newJobs) => {
              // Same two-phase start as the dropzone: the jobs are known to
              // the store before their workers exist, so no final event can
              // be lost for a fast-finished file.
              store.addJobs(newJobs)
              return api
                .startJobs(newJobs.map((job) => job.id))
                .then(() => {
                  store.toast(
                    'success',
                    tRef.current('toast.enqueued', {
                      count: formatNumber(newJobs.length, store.lang),
                    }),
                  )
                })
                .catch((err: unknown) => {
                  store.removeJobs(newJobs.map((job) => job.id))
                  const message = String(err)
                  if (message.includes('ffmpeg_missing')) {
                    store.toast('error', tRef.current('error.ffmpeg_missing'))
                  } else {
                    store.toast('error', translateBackendError(message, tRef.current))
                  }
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

    const unlistenOpenPromise = listenOpenFilesPending(drainOpenFiles)
    // Pick up files that arrived before this listener was registered.
    drainOpenFiles()

    return () => {
      active = false
      unlistenPromise
        .then((unlisten) => unlisten())
        .catch(() => undefined)
      unlistenOpenPromise
        .then((unlisten) => unlisten())
        .catch(() => undefined)
    }
  }, [])
}
