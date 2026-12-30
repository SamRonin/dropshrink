// @vitest-environment jsdom
import { act, cleanup, render, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { useAppStore } from '../store/useAppStore'
import type { AppSettings, ThemeMode } from '../types'
import { useTheme } from './useTheme'

const setThemeMock = vi.fn<(theme: 'dark' | 'light' | null) => Promise<void>>()
const themeMock = vi.fn<() => Promise<'dark' | 'light' | null>>()
let themeChangedHandler: ((event: { payload: 'dark' | 'light' }) => void) | null = null
const unlistenMock = vi.fn()

vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({
    setTheme: setThemeMock,
    theme: themeMock,
    onThemeChanged: vi.fn(
      async (cb: (event: { payload: 'dark' | 'light' }) => void) => {
        themeChangedHandler = cb
        return unlistenMock
      },
    ),
  }),
}))

function makeSettings(theme: ThemeMode): AppSettings {
  return {
    maxConcurrent: 2,
    webCodec: 'h264',
    audioCodec: 'auto',
    autoSave: true,
    outputDir: null,
    stripMetadata: true,
    hwAccel: true,
    ffmpegDir: null,
    theme,
    qualityMode: 'preset',
    quality: 70,
    targetSizeMb: null,
    resizeWidth: null,
    resizeHeight: null,
    keepAspect: true,
  }
}

function ThemeHarness() {
  useTheme()
  return null
}

describe('useTheme', () => {
  let mediaListeners: Array<(e: MediaQueryListEvent) => void> = []
  let mediaMatches = false

  beforeEach(() => {
    mediaListeners = []
    mediaMatches = false
    themeChangedHandler = null
    setThemeMock.mockReset().mockResolvedValue(undefined)
    themeMock.mockReset().mockResolvedValue('light')
    unlistenMock.mockReset()

    Object.defineProperty(window, 'matchMedia', {
      writable: true,
      configurable: true,
      value: vi.fn(() => ({
        get matches() {
          return mediaMatches
        },
        addEventListener: (_: string, cb: (e: MediaQueryListEvent) => void) => {
          mediaListeners.push(cb)
        },
        removeEventListener: (_: string, cb: (e: MediaQueryListEvent) => void) => {
          mediaListeners = mediaListeners.filter((item) => item !== cb)
        },
      })),
    })

    useAppStore.setState({
      settings: null,
      themePreview: null,
      settingsOpen: false,
    })
    delete document.documentElement.dataset.theme
    document.documentElement.style.colorScheme = ''
    document.documentElement.classList.remove('theme-switching')
  })

  afterEach(() => {
    cleanup()
    vi.clearAllMocks()
  })

  it('releases window override before querying OS theme when switching to system', async () => {
    useAppStore.setState({ settings: makeSettings('dark') })
    render(<ThemeHarness />)

    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(setThemeMock).toHaveBeenCalledWith('dark')

    setThemeMock.mockClear()
    themeMock.mockResolvedValue('light')

    act(() => {
      useAppStore.getState().setSettings(makeSettings('system'))
    })

    await waitFor(() => {
      expect(document.documentElement.dataset.theme).toBe('light')
    })

    expect(document.documentElement.style.colorScheme).toBe('light')
    expect(setThemeMock).toHaveBeenCalledWith(null)
    expect(setThemeMock.mock.invocationCallOrder[0]).toBeLessThan(
      themeMock.mock.invocationCallOrder[0],
    )
  })

  it('updates theme live on OS themeChanged and matchMedia events in system mode', async () => {
    themeMock.mockResolvedValue('dark')
    useAppStore.setState({ settings: makeSettings('system') })
    render(<ThemeHarness />)

    await waitFor(() => {
      expect(document.documentElement.dataset.theme).toBe('dark')
      expect(themeChangedHandler).not.toBeNull()
    })

    act(() => {
      themeChangedHandler?.({ payload: 'light' })
    })
    expect(document.documentElement.dataset.theme).toBe('light')

    act(() => {
      for (const listener of mediaListeners) {
        listener({ matches: false } as MediaQueryListEvent)
      }
    })
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('applies explicit dark/light modes and ignores OS change events', async () => {
    useAppStore.setState({ settings: makeSettings('light') })
    render(<ThemeHarness />)

    expect(document.documentElement.dataset.theme).toBe('light')
    expect(setThemeMock).toHaveBeenCalledWith('light')
    expect(themeChangedHandler).toBeNull()
    expect(mediaListeners).toHaveLength(0)

    act(() => {
      useAppStore.getState().setSettings(makeSettings('dark'))
    })

    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(setThemeMock).toHaveBeenCalledWith('dark')
  })

  it('supports instant themePreview and reverts on setSettingsOpen(false)', async () => {
    useAppStore.setState({ settings: makeSettings('dark'), settingsOpen: true })
    render(<ThemeHarness />)
    expect(document.documentElement.dataset.theme).toBe('dark')

    act(() => {
      useAppStore.getState().setThemePreview('light')
    })
    expect(document.documentElement.dataset.theme).toBe('light')

    act(() => {
      useAppStore.getState().setSettingsOpen(false)
    })
    expect(useAppStore.getState().themePreview).toBeNull()
    expect(document.documentElement.dataset.theme).toBe('dark')
  })

  it('adds theme-switching class briefly and clears it on the next animation frame', async () => {
    const rafCallbacks: FrameRequestCallback[] = []
    const origRaf = window.requestAnimationFrame
    const origCancelRaf = window.cancelAnimationFrame
    window.requestAnimationFrame = ((cb: FrameRequestCallback) => {
      rafCallbacks.push(cb)
      return rafCallbacks.length
    }) as typeof window.requestAnimationFrame
    window.cancelAnimationFrame = vi.fn()

    try {
      useAppStore.setState({ settings: makeSettings('dark') })
      render(<ThemeHarness />)
      rafCallbacks.splice(0).forEach((cb) => cb(0))
      expect(document.documentElement.classList.contains('theme-switching')).toBe(false)

      act(() => {
        useAppStore.getState().setSettings(makeSettings('light'))
      })
      expect(document.documentElement.dataset.theme).toBe('light')
      expect(document.documentElement.classList.contains('theme-switching')).toBe(true)

      act(() => {
        rafCallbacks.splice(0).forEach((cb) => cb(16))
      })
      expect(document.documentElement.classList.contains('theme-switching')).toBe(false)
    } finally {
      window.requestAnimationFrame = origRaf
      window.cancelAnimationFrame = origCancelRaf
    }
  })

  it('resolves Android system theme synchronously without calling desktop window IPC', () => {
    const origUa = navigator.userAgent
    const win = window as Window & {
      __DROPSHRINK_ANDROID__?: {
        getSystemTheme: () => string
        setResolvedTheme: (theme: string) => void
      }
    }
    const prevBridge = win.__DROPSHRINK_ANDROID__
    Object.defineProperty(navigator, 'userAgent', {
      configurable: true,
      value: 'Mozilla/5.0 (Linux; Android 14)',
    })
    const setResolvedTheme = vi.fn()
    win.__DROPSHRINK_ANDROID__ = {
      getSystemTheme: () => 'light',
      setResolvedTheme,
    }

    try {
      useAppStore.setState({ settings: makeSettings('system') })
      render(<ThemeHarness />)

      expect(document.documentElement.dataset.theme).toBe('light')
      expect(setThemeMock).not.toHaveBeenCalled()
      expect(themeMock).not.toHaveBeenCalled()
      expect(setResolvedTheme).toHaveBeenCalledWith('light')
    } finally {
      Object.defineProperty(navigator, 'userAgent', {
        configurable: true,
        value: origUa,
      })
      if (prevBridge === undefined) delete win.__DROPSHRINK_ANDROID__
      else win.__DROPSHRINK_ANDROID__ = prevBridge
    }
  })
})
