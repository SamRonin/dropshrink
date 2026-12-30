import { useEffect, useRef, useState } from 'react'
import { openUrl } from '@tauri-apps/plugin-opener'
import { AnimatePresence, motion } from 'framer-motion'
import { Download, ExternalLink, Sparkles, X } from 'lucide-react'

import { useDialog } from '../hooks/useDialog'
import {
  api,
  getAndroidBridge,
  isOfficialReleaseUrl,
  listenUpdateProgress,
} from '../lib/tauri'
import { formatNumber } from '../lib/format'
import { useI18n } from '../i18n'
import { useAppStore } from '../store/useAppStore'

export function UpdateDialog() {
  const { t, lang } = useI18n()
  const updateInfo = useAppStore((s) => s.updateInfo)
  const open = useAppStore((s) => s.updateModalOpen)
  const setOpen = useAppStore((s) => s.setUpdateModalOpen)
  const toast = useAppStore((s) => s.toast)

  const [downloading, setDownloading] = useState(false)
  const [percent, setPercent] = useState(0)
  const panelRef = useRef<HTMLDivElement>(null)

  const visible = Boolean(open && updateInfo)

  // Proper Escape & Android Back button handling + focus trap + focus restore.
  // While actively downloading, intercept Back/Escape without dismissing the app.
  useDialog({
    id: 'update-dialog',
    open: visible,
    onClose: () => setOpen(false),
    panelRef,
    blockEscape: downloading,
  })

  useEffect(() => {
    if (!open) return
    let disposed = false
    let unlisten: (() => void) | undefined
    void listenUpdateProgress((p) => {
      if (!disposed && p.percent != null) setPercent(Math.round(p.percent))
    })
      .then((fn) => {
        if (disposed) fn()
        else unlisten = fn
      })
      .catch(() => undefined)
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [open])

  const openOfficialRelease = async () => {
    if (!updateInfo || !isOfficialReleaseUrl(updateInfo.releaseUrl)) {
      toast('error', t('error.update_unverified'))
      return
    }
    await openUrl(updateInfo.releaseUrl).catch(() => undefined)
  }

  const onInstall = async () => {
    if (!updateInfo) return
    if (!updateInfo.assetUrl || !updateInfo.assetName || !updateInfo.assetSha256) {
      await openOfficialRelease()
      return
    }
    setDownloading(true)
    setPercent(0)
    try {
      const result = await api.downloadAndInstallUpdate(
        updateInfo.assetUrl,
        updateInfo.assetName,
      )
      if (result.action === 'android_install') {
        const bridge = getAndroidBridge()
        const status = bridge?.installApk?.(result.path) ?? 'error:bridge_missing'
        if (status === 'permission_required') {
          toast('info', t('update.permissionNeeded'))
        } else if (status.startsWith('error:')) {
          toast('error', status)
        }
      } else if (result.action === 'restarting') {
        toast('success', t('update.restarting'))
      } else {
        toast('success', t('update.opened'))
      }
    } catch (err) {
      toast('error', String(err))
    } finally {
      setDownloading(false)
    }
  }

  return (
    <AnimatePresence>
      {visible && updateInfo && (
        <motion.div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 sm:bg-black/60 sm:backdrop-blur-sm"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.15 }}
          onClick={() => !downloading && setOpen(false)}
        >
          <motion.div
            ref={panelRef}
            role="dialog"
            aria-modal="true"
            aria-labelledby="update-dialog-title"
            tabIndex={-1}
            className="panel flex max-h-[calc(100dvh-2rem)] w-full max-w-md flex-col p-5 sm:p-6 outline-none"
            initial={{ opacity: 0, scale: 0.96, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.97, y: 4 }}
            transition={{ duration: 0.18 }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-start justify-between gap-2.5">
              <div className="flex min-w-0 items-center gap-2.5">
                <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-accent-400/15 text-accent-300">
                  <Sparkles className="h-4 w-4" aria-hidden="true" />
                </span>
                <div className="min-w-0">
                  <h2 id="update-dialog-title" className="text-base font-semibold text-zinc-100">
                    {t('update.title')}
                  </h2>
                  <p className="text-xs text-zinc-400">
                    {t('update.subtitle', {
                      version: updateInfo.version,
                      current: updateInfo.currentVersion,
                    })}
                  </p>
                </div>
              </div>
              <button
                type="button"
                disabled={downloading}
                onClick={() => setOpen(false)}
                aria-label={t('common.close')}
                className="icon-btn shrink-0 disabled:opacity-40"
              >
                <X className="h-4 w-4" aria-hidden="true" />
              </button>
            </div>

            {updateInfo.releaseNotes && (
              <div className="mt-4 min-h-0 flex-1 overflow-y-auto rounded-xl border border-overlay/[0.06] bg-ink-900 p-3.5">
                <p className="mb-1.5 text-[11px] font-medium text-zinc-400">{t('update.notes')}</p>
                <div
                  className="whitespace-pre-wrap break-words text-xs leading-relaxed text-zinc-300"
                  dir="auto"
                >
                  {updateInfo.releaseNotes}
                </div>
              </div>
            )}

            {downloading && (
              <div className="mt-4">
                <div
                  dir="ltr"
                  role="progressbar"
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={Math.round(Math.max(0, Math.min(100, percent)))}
                  className="h-1.5 overflow-hidden rounded-full bg-overlay/[0.08]"
                >
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-accent-400 to-emerald-400 transition-all duration-150"
                    style={{ width: `${Math.max(2, Math.min(100, percent))}%` }}
                  />
                </div>
                <p className="mt-1.5 text-center text-xs text-zinc-400">
                  {t('update.downloading', { percent: formatNumber(percent, lang) })}
                </p>
              </div>
            )}

            <div className="mt-5 flex flex-wrap items-center justify-between gap-2">
              <button
                type="button"
                onClick={() => void openOfficialRelease()}
                className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1.5 text-xs text-zinc-400 transition-colors hover:text-zinc-200"
              >
                <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                {t('update.openRelease')}
              </button>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={downloading}
                  onClick={() => setOpen(false)}
                  className="rounded-xl px-4 py-2 text-sm text-zinc-400 transition-colors hover:text-zinc-200 disabled:opacity-50"
                >
                  {t('update.later')}
                </button>
                <button
                  type="button"
                  disabled={downloading}
                  onClick={() => void onInstall()}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-accent-500 px-4 py-2 text-sm font-semibold text-zinc-950 transition-all hover:bg-accent-400 active:scale-95 disabled:opacity-60"
                >
                  <Download className="h-4 w-4" aria-hidden="true" />
                  {t('update.install')}
                </button>
              </div>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  )
}
