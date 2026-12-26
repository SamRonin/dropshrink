import { useEffect, useRef } from 'react'

import {
  api,
  getAndroidBridge,
  isMobilePlatform,
  listenJobUpdate,
  listenOpenFilesPending,
  mimeTypeForFile,
} from '../lib/tauri'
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
    const {
      setSettings,
      setFfmpeg,
      setAppVersion,
      setDefaultOutputDir,
      setUpdateInfo,
      setUpdateModalOpen,
      applyUpdate,
      toast,
    } = useAppStore.getState()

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

    // Silently check GitHub Releases for a newer version on startup.
    // Offline/network failures are ignored because DropShrink is offline-first.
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
              return api.shouldAutostart().catch(() => false).then((autostart) => {
                store.addJobs(newJobs)
                void api.beginImports(
                  newJobs.filter((job) => job.status === 'importing').map((job) => job.id),
                )
                if (autostart) {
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
      if (
        isMobilePlatform() &&
        update.status === 'done' &&
        update.outputSize != null
      ) {
        const store = useAppStore.getState()
        if (store.settings?.autoSave !== false) {
          const job = store.jobs.find((j) => j.id === update.id)
          const outputPath = update.outputPath ?? job?.outputPath
          if (outputPath) {
            const fileName = outputPath.split(/[\\/]/).pop() ?? `ds-${job?.fileName ?? 'output'}`
            const treeUri = store.settings?.outputDir ?? ''
            const bridge = getAndroidBridge()
            if (bridge?.autoSaveFile) {
              bridge.autoSaveFile(outputPath, fileName, mimeTypeForFile(fileName), treeUri)
            } else if (bridge?.saveToDownloads) {
              bridge.saveToDownloads(outputPath, fileName, mimeTypeForFile(fileName))
            }
          }
        }
      }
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
    // Pick up files that arrived before this listener was registered.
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
