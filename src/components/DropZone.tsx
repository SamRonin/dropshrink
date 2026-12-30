import { useCallback, useEffect } from 'react'
import type {
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
} from 'react'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { FolderOpen, ShieldCheck, UploadCloud } from 'lucide-react'

import { PICK_FILES_EVENT } from '../hooks/useHotkeys'
import { ALL_SUPPORTED_EXTENSIONS, api, fileExtension, isMobilePlatform } from '../lib/tauri'
import { hapticTap } from '../lib/haptics'
import { translateBackendError } from '../lib/jobActions'
import { formatNumber } from '../lib/format'
import { useI18n } from '../i18n'
import { useAppStore } from '../store/useAppStore'

/**
 * Primary file selection area placed first in the user flow.
 * Desktop supports drag-and-drop + browse; mobile emphasizes clean one-tap
 * gallery/file picking without desktop drag-and-drop clutter.
 */
export function DropZone() {
  const { t, lang } = useI18n()
  const preset = useAppStore((s) => s.preset)
  const mode = useAppStore((s) => s.mode)
  const targetFormat = useAppStore((s) => s.targetFormat)
  const isEmpty = useAppStore((s) => s.jobs.length === 0)
  const isDragging = useAppStore((s) => s.isDragging)
  const setDragging = useAppStore((s) => s.setDragging)
  const addJobs = useAppStore((s) => s.addJobs)
  const toast = useAppStore((s) => s.toast)

  const isMobile = isMobilePlatform()

  const handlePaths = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) return

      const supported = new Set<string>(ALL_SUPPORTED_EXTENSIONS)
      const validPaths = paths.filter(
        (p) => p.startsWith('content://') || supported.has(fileExtension(p)),
      )

      if (validPaths.length === 0) {
        toast('error', t('toast.unsupported'))
        return
      }

      api
        .enqueueFiles(
          validPaths,
          preset,
          mode,
          mode === 'convert' ? targetFormat : null,
        )
        .then((newJobs) => {
          addJobs(newJobs)
          void api.beginImports(
            newJobs.filter((job) => job.status === 'importing').map((job) => job.id),
          )
          hapticTap()
          toast(
            'success',
            t('toast.enqueued', { count: formatNumber(newJobs.length, lang) }),
          )
        })
        .catch((err: unknown) => {
          const message = String(err)
          if (message.includes('ffmpeg_missing')) {
            toast('error', t('error.ffmpeg_missing'))
          } else {
            toast('error', translateBackendError(message, t))
          }
        })
    },
    [addJobs, lang, mode, preset, t, targetFormat, toast],
  )

  // Native OS drag & drop (Tauri desktop webview events).
  useEffect(() => {
    if (isMobile) return
    let unlisten: (() => void) | undefined
    let disposed = false

    try {
      void getCurrentWebview()
        .onDragDropEvent((event) => {
          const payload = event.payload
          if (payload.type === 'enter' || payload.type === 'over') {
            setDragging(true)
          } else if (payload.type === 'leave') {
            setDragging(false)
          } else if (payload.type === 'drop') {
            setDragging(false)
            handlePaths(payload.paths)
          }
        })
        .then((fn) => {
          if (disposed) fn()
          else unlisten = fn
        })
        .catch(() => undefined)
    } catch {
      // Plain browser preview — no native drag-drop.
    }

    return () => {
      disposed = true
      unlisten?.()
    }
  }, [handlePaths, isMobile, setDragging])

  const browse = useCallback(async () => {
    try {
      const result = await openDialog({
        multiple: true,
        title: t('drop.filter'),
        filters: [{ name: t('drop.filter'), extensions: ALL_SUPPORTED_EXTENSIONS }],
      })
      const picked =
        result == null ? [] : Array.isArray(result) ? result : [result]
      handlePaths(picked)
    } catch (err) {
      const msg = String(err)
      if (/cancel/i.test(msg)) return
      toast('error', msg)
    }
  }, [handlePaths, t, toast])

  useEffect(() => {
    const onPickFiles = () => {
      void browse()
    }
    window.addEventListener(PICK_FILES_EVENT, onPickFiles)
    return () => window.removeEventListener(PICK_FILES_EVENT, onPickFiles)
  }, [browse])

  const onZoneClick = (event: ReactMouseEvent<HTMLDivElement>) => {
    event.preventDefault()
    void browse()
  }

  const onZoneKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (
      (event.key === 'Enter' || event.key === ' ') &&
      event.target === event.currentTarget
    ) {
      event.preventDefault()
      void browse()
    }
  }

  const zoneClasses = [
    'relative flex w-full cursor-pointer select-none flex-col items-center justify-center rounded-3xl text-center transition-colors duration-150',
    isMobile
      ? 'border border-overlay/[0.08] bg-ink-900/60 active:bg-ink-900'
      : 'border-2 border-dashed',
    !isMobile &&
      (isDragging
        ? 'border-accent-400 bg-accent-400/[0.06] shadow-glow'
        : 'border-overlay/[0.08] bg-ink-900/40 hover:border-overlay/20 hover:bg-ink-900/70'),
    isEmpty ? 'min-h-[300px] gap-4 px-6 py-10' : 'px-4 py-3 sm:px-5',
  ]
    .filter(Boolean)
    .join(' ')

  return (
    <div
      role="button"
      tabIndex={0}
      aria-label={isMobile ? t('drop.title.mobile') : t('drop.title')}
      onClick={onZoneClick}
      onKeyDown={onZoneKeyDown}
      className={zoneClasses}
    >
      {isDragging ? (
        <div className="flex flex-col items-center gap-2 text-accent-200">
          <UploadCloud className="h-8 w-8" aria-hidden="true" />
          <p className="text-base font-semibold">{t('drop.dragOver')}</p>
        </div>
      ) : isEmpty ? (
        <>
          <div className="flex h-16 w-16 items-center justify-center rounded-2xl bg-gradient-to-br from-accent-400/25 to-accent-600/10 text-accent-300 ring-1 ring-inset ring-overlay/10">
            {isMobile ? (
              <FolderOpen className="h-8 w-8" aria-hidden="true" />
            ) : (
              <UploadCloud className="h-8 w-8" aria-hidden="true" />
            )}
          </div>
          <div className="space-y-1.5">
            <h1 className="text-xl font-semibold text-zinc-100">
              {isMobile ? t('drop.title.mobile') : t('drop.title')}
            </h1>
            <p className="mx-auto max-w-md text-sm leading-relaxed text-zinc-400">
              {isMobile ? t('drop.subtitle.mobile') : t('drop.subtitle')}
            </p>
          </div>
          <button
            type="button"
            onClick={(event) => {
              event.stopPropagation()
              void browse()
            }}
            className="mt-1 inline-flex h-11 items-center gap-2 rounded-2xl bg-accent-500 px-6 text-sm font-semibold text-zinc-950 transition-transform hover:bg-accent-400 active:scale-95"
          >
            <FolderOpen className="h-4 w-4" aria-hidden="true" />
            {isMobile ? t('drop.browse.mobile') : t('drop.browse')}
          </button>
          <p className="rounded-full bg-overlay/[0.04] px-3.5 py-1.5 text-[11px] text-zinc-500">
            {t('drop.hint')}
          </p>
          <span className="inline-flex items-center gap-1.5 text-[11px] text-emerald-300/80">
            <ShieldCheck className="h-3.5 w-3.5" aria-hidden="true" />
            {t('drop.privacyNote')}
          </span>
        </>
      ) : (
        <div className="flex w-full items-center justify-between gap-3">
          <div className="flex min-w-0 items-center gap-3">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-overlay/[0.05] text-accent-300">
              {isMobile ? (
                <FolderOpen className="h-[18px] w-[18px]" aria-hidden="true" />
              ) : (
                <UploadCloud className="h-[18px] w-[18px]" aria-hidden="true" />
              )}
            </div>
            <div className="min-w-0 text-start">
              <p className="truncate text-sm font-medium text-zinc-200">
                {t('drop.addMore')}
              </p>
              <p className="truncate text-[11px] text-zinc-500">{t('drop.hint')}</p>
            </div>
          </div>
          <button
            type="button"
            onClick={(event) => {
              event.stopPropagation()
              void browse()
            }}
            className="inline-flex h-10 shrink-0 items-center gap-1.5 rounded-xl bg-overlay/[0.06] px-3.5 text-xs font-medium text-zinc-100 transition-colors hover:bg-overlay/10"
          >
            <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
            {t('drop.browse')}
          </button>
        </div>
      )}
    </div>
  )
}
