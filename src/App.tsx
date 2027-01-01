import { useCallback, useEffect, useState } from 'react'

import { DropZone } from './components/DropZone'
import { Footer } from './components/Footer'
import { Header } from './components/Header'
import { LaunchSplash } from './components/LaunchSplash'
import { PresetSelector } from './components/PresetSelector'
import { PreviewDialog } from './components/PreviewDialog'
import { QualityResizePanel } from './components/QualityResizePanel'
import { QueueList } from './components/QueueList'
import { SettingsDialog } from './components/SettingsDialog'
import { Toaster } from './components/Toaster'
import { UpdateDialog } from './components/UpdateDialog'
import { useHotkeys } from './hooks/useHotkeys'
import { useTauriEvents } from './hooks/useTauriEvents'
import { useTheme } from './hooks/useTheme'
import { useAppStore } from './store/useAppStore'

export default function App() {
  useTauriEvents()
  useHotkeys()
  useTheme()

  const hasJobs = useAppStore((s) => s.jobs.length > 0)
  const uiMode = useAppStore((s) => s.uiMode)
  const [showSplash, setShowSplash] = useState(true)

  const handleSplashComplete = useCallback(() => {
    setShowSplash(false)
  }, [])

  // Suppress native browser context menu outside editable fields so long-press
  // on mobile or right-click on desktop feels like a native app, not a webpage.
  useEffect(() => {
    const onContextMenu = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) {
        return
      }
      event.preventDefault()
    }
    window.addEventListener('contextmenu', onContextMenu)
    return () => window.removeEventListener('contextmenu', onContextMenu)
  }, [])

  return (
    <>
      <div
        aria-hidden={showSplash || undefined}
        className={`flex h-full flex-col overflow-hidden bg-ink-950${
          showSplash ? ' pointer-events-none' : ''
        }`}
      >
        <Header />
        <main className="flex-1 overflow-y-auto overscroll-contain px-4 py-5 sm:px-6 sm:py-6">
          <div className="mx-auto flex w-full max-w-2xl flex-col gap-5">
            {/* File selection comes FIRST so users immediately pick files without facing settings */}
            <DropZone />
            {hasJobs && (
              <>
                <PresetSelector />
                {uiMode === 'advanced' && <QualityResizePanel />}
                <QueueList />
              </>
            )}
          </div>
        </main>
        <Footer />
        <SettingsDialog />
        <PreviewDialog />
        <UpdateDialog />
        <Toaster />
      </div>
      {showSplash && <LaunchSplash onComplete={handleSplashComplete} />}
    </>
  )
}
