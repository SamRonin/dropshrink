import { useLayoutEffect } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'

import type { ThemeMode } from '../types'
import { useAppStore } from '../store/useAppStore'

const LIGHT_QUERY = '(prefers-color-scheme: light)'

type ResolvedTheme = 'dark' | 'light'

interface AndroidThemeBridge {
  getSystemTheme?: () => string
  setResolvedTheme?: (theme: string) => void
}

let themeSwitchRaf: number | null = null
let lastBarBridge: AndroidThemeBridge | null = null
let lastBarTheme: ResolvedTheme | null = null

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
  const domChanged =
    root.dataset.theme !== resolved || root.style.colorScheme !== resolved

  if (domChanged) {
    // Disable CSS transitions for one paint frame so every theme-driven color
    // flips instantaneously instead of interpolating dozens of nodes on mobile.
    root.classList.add('theme-switching')
    root.dataset.theme = resolved
    root.style.colorScheme = resolved
    // Force a single synchronous style/layout commit while transitions are off.
    void root.offsetHeight

    if (typeof window.requestAnimationFrame === 'function') {
      if (themeSwitchRaf !== null && typeof window.cancelAnimationFrame === 'function') {
        window.cancelAnimationFrame(themeSwitchRaf)
      }
      themeSwitchRaf = window.requestAnimationFrame(() => {
        themeSwitchRaf = null
        root.classList.remove('theme-switching')
      })
    } else {
      root.classList.remove('theme-switching')
    }
  }

  const bridge = getAndroidBridge()
  if (
    bridge &&
    typeof bridge.setResolvedTheme === 'function' &&
    (bridge !== lastBarBridge || lastBarTheme !== resolved)
  ) {
    lastBarBridge = bridge
    lastBarTheme = resolved
    try {
      bridge.setResolvedTheme(resolved)
    } catch {
      lastBarTheme = null
    }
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

  useLayoutEffect(() => {
    if (mode === null) {
      applyDomTheme('dark')
      return
    }

    const onAndroid = isAndroidDevice()

    if (mode === 'dark' || mode === 'light') {
      applyDomTheme(mode)
      if (!onAndroid) {
        try {
          void getCurrentWindow().setTheme(mode).catch(() => undefined)
        } catch {
          /* outside Tauri, or the window API is unavailable */
        }
      }
      return
    }

    const query = window.matchMedia(LIGHT_QUERY)
    let cancelled = false
    let unlistenTauri: (() => void) | null = null
    let mediaAttached = false
    let androidAttached = false

    const resolveAndroidTheme = (): ResolvedTheme => {
      const bridgeTheme = getAndroidBridge()?.getSystemTheme?.()
      if (bridgeTheme === 'light' || bridgeTheme === 'dark') {
        return bridgeTheme
      }
      // On Android, Tauri/Wry's window.theme() can falsely report 'light'
      // before the native bridge attaches. Default to 'dark' briefly and
      // immediately re-sync when `dropshrink:android-theme` fires on attach.
      return 'dark'
    }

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

    // On Android, read the native theme synchronously and avoid desktop IPC.
    if (onAndroid) {
      applyDomTheme(resolveAndroidTheme())
      query.addEventListener('change', onMediaChange)
      mediaAttached = true
      window.addEventListener('dropshrink:android-theme', onAndroidTheme)
      androidAttached = true
      return () => {
        cancelled = true
        if (mediaAttached) query.removeEventListener('change', onMediaChange)
        if (androidAttached) {
          window.removeEventListener('dropshrink:android-theme', onAndroidTheme)
        }
      }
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
