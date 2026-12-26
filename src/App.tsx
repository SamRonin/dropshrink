import { useEffect } from 'react'

import { DropZone } from './components/DropZone'
import { Footer } from './components/Footer'
import { Header } from './components/Header'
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

export default function App() {
  useTauriEvents()
  useHotkeys()
  useTheme()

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
    <div className="flex h-full flex-col overflow-hidden bg-ink-950">
      <Header />
      <main className="flex-1 overflow-y-auto px-4 py-6 sm:px-6">
        <div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
          <PresetSelector />
          <QualityResizePanel />
          <DropZone />
          <QueueList />
        </div>
      </main>
      <Footer />
      <SettingsDialog />
      <PreviewDialog />
      <UpdateDialog />
      <Toaster />
    </div>
  )
}
