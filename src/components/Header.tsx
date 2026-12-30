import { Settings } from 'lucide-react'

import { BrandMark } from './BrandMark'
import { useI18n } from '../i18n'
import { useAppStore } from '../store/useAppStore'

export function Header() {
  const { t } = useI18n()
  const setSettingsOpen = useAppStore((s) => s.setSettingsOpen)

  return (
    <header className="sticky top-0 z-40 flex min-h-14 shrink-0 items-center justify-between gap-4 border-b border-overlay/5 bg-ink-950/95 px-4 pt-[env(safe-area-inset-top)] sm:bg-ink-950/80 sm:px-6 sm:backdrop-blur-md">
      <div className="flex min-w-0 items-center gap-3">
        <BrandMark />
        <span className="hidden truncate text-xs text-zinc-500 sm:inline">
          {t('app.tagline')}
        </span>
      </div>

      <button
        type="button"
        className="icon-btn shrink-0"
        aria-label={t('header.settings')}
        onClick={() => setSettingsOpen(true)}
      >
        <Settings className="h-[18px] w-[18px]" />
      </button>
    </header>
  )
}
