import { useEffect } from 'react'

import { hasOpenDialog } from './useDialog'
import { useAppStore } from '../store/useAppStore'
import { SUPPORTED_LANGS, useI18n } from '../i18n'

/** Window event name DropZone listens for to open the native file picker. */
export const PICK_FILES_EVENT = 'dropshrink:pick-files'

/**
 * Global keyboard shortcuts (ignored when a modal dialog is open):
 * - Ctrl/Cmd + O → open the native file picker
 * - Ctrl/Cmd + , → open the settings dialog
 * - Ctrl/Cmd + L → cycle UI language (fa -> en -> ar -> fa)
 */
export function useHotkeys(): void {
  const { lang, setLang } = useI18n()

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || hasOpenDialog()) return

      const key = event.key.toLowerCase()
      if (key === 'o') {
        event.preventDefault()
        window.dispatchEvent(new CustomEvent(PICK_FILES_EVENT))
      } else if (event.key === ',') {
        event.preventDefault()
        useAppStore.getState().setSettingsOpen(true)
      } else if (key === 'l') {
        event.preventDefault()
        const idx = SUPPORTED_LANGS.indexOf(lang)
        setLang(SUPPORTED_LANGS[(idx + 1) % SUPPORTED_LANGS.length])
      }
    }

    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [lang, setLang])
}
