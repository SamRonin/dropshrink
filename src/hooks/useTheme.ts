import { useEffect } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'

import type { ThemeMode } from '../types'
import { useAppStore } from '../store/useAppStore'

const LIGHT_QUERY = '(prefers-color-scheme: light)'

type ResolvedTheme = 'dark' | 'light'

interface AndroidThemeBridge {
  getSystemTheme?: () => string
  setResolvedTheme?: (theme: string) => void
}

function getAndroidBridge(): AndroidThemeBridge | undefined {
  if (typeof window === 'undefined') return undefined
  return (window as Window & { __DROPSHRINK_ANDROID__?: AndroidThemeBridge })
    .__DROPSHRINK_ANDROID__
}

function isLinuxDesktop(): boolean {
  if (typeof navigator === 'undefined') return false
  return /Linux/i.test(navigator.userAgent) && !/Android/i.test(navigator.userAgent)
}

function isAndroidDevice(): boolean {
  if (typeof navigator === 'undefined') return false
  return /Android/i.test(navigator.userAgent)
}

function applyDomTheme(resolved: ResolvedTheme): void {
  const root = document.documentElement
  root.dataset.theme = resolved
  root.style.colorScheme = resolved
  try {
    getAndroidBridge()?.setResolvedTheme?.(resolved)
  } catch {
    /* Android bridge unavailable */
  }
}

/**
 * Applies the chosen theme to the document: `data-theme` on <html> (which the
 * CSS variables in index.css read), the browser colour-scheme, Android system
 * bars (via bridge when present), and the native desktop window theme.
 * `system` releases any explicit window override and follows the OS live.
 */
export function useTheme(): void {
  const mode: ThemeMode | null = useAppStore(
    (s) => s.themePreview ?? s.settings?.theme ?? null,
  )

  useEffect(() => {
    if (mode === null) {
      applyDomTheme('dark')
      return
    }

    if (mode === 'dark' || mode === 'light') {
      applyDomTheme(mode)
      try {
        void getCurrentWindow().setTheme(mode).catch(() => undefined)
      } catch {
        /* outside Tauri, or the window API is unavailable */
      }
      return
    }

    const query = window.matchMedia(LIGHT_QUERY)
    let cancelled = false
    let unlistenTauri: (() => void) | null = null
    let mediaAttached = false
    let androidAttached = false

    const onMediaChange = (e: MediaQueryListEvent) => {
      if (!cancelled) applyDomTheme(e.matches ? 'light' : 'dark')
    }

    const onAndroidTheme = () => {
      if (cancelled) return
      const t = getAndroidBridge()?.getSystemTheme?.()
      applyDomTheme(
        t === 'light' || t === 'dark' ? t : query.matches ? 'light' : 'dark',
      )
    }

    void (async () => {
      // Release any previous explicit window override first so OS theme can
      // be queried accurately instead of echoing our own forced theme back.
      try {
        await getCurrentWindow().setTheme(null)
      } catch {
        /* outside Tauri or mobile */
      }

      let resolved: ResolvedTheme
      const androidTheme = getAndroidBridge()?.getSystemTheme?.()
      if (androidTheme === 'light' || androidTheme === 'dark') {
        resolved = androidTheme
      } else if (isAndroidDevice()) {
        // On Android, Tauri/Wry's window.theme() can falsely report 'light'
        // before the native bridge attaches. Default to 'dark' briefly and
        // immediately re-sync when `dropshrink:android-theme` fires on attach.
        resolved = 'dark'
      } else {
        let winTheme: string | null = null
        try {
          winTheme = await getCurrentWindow().theme()
        } catch {
          winTheme = null
        }

        if (winTheme === 'light' || winTheme === 'dark') {
          resolved = winTheme
          // On Linux (tao 0.37.1), WindowRequest::SetTheme(None) resets GTK3's
          // `gtk-application-prefer-dark-theme` to false even when the portal
          // reports Dark. Re-assert 'dark' so GTK titlebar/controls stay dark.
          if (isLinuxDesktop() && winTheme === 'dark') {
            try {
              await getCurrentWindow().setTheme('dark')
            } catch {
              /* ignore */
            }
          }
        } else {
          resolved = query.matches ? 'light' : 'dark'
        }
      }

      if (cancelled) return
      applyDomTheme(resolved)

      query.addEventListener('change', onMediaChange)
      mediaAttached = true
      window.addEventListener('dropshrink:android-theme', onAndroidTheme)
      androidAttached = true

      try {
        const unlisten = await getCurrentWindow().onThemeChanged(({ payload }) => {
          if (!cancelled && (payload === 'light' || payload === 'dark')) {
            applyDomTheme(payload)
          }
        })
        if (cancelled) {
          unlisten()
        } else {
          unlistenTauri = unlisten
        }
      } catch {
        /* outside Tauri or mobile */
      }
    })()

    return () => {
      cancelled = true
      if (mediaAttached) query.removeEventListener('change', onMediaChange)
      if (androidAttached) {
        window.removeEventListener('dropshrink:android-theme', onAndroidTheme)
      }
      unlistenTauri?.()
    }
  }, [mode])
}
