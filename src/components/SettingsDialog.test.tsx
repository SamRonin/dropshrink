// @vitest-environment jsdom
import React from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'

import { I18nProvider } from '../i18n'
import { useAppStore } from '../store/useAppStore'
import { SettingsDialog } from './SettingsDialog'
import type { AppSettings } from '../types'

vi.mock('framer-motion', () => {
  const passthrough =
    (tag: string) =>
    (props: Record<string, unknown>): React.ReactElement => {
      const { initial, animate, exit, transition, layout, ...rest } = props
      return React.createElement(tag, rest)
    }
  return {
    motion: new Proxy({}, { get: (_target, tag: string) => passthrough(tag) }),
    AnimatePresence: ({ children }: { children?: React.ReactNode }) => children,
  }
})

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn().mockResolvedValue(null),
}))

let mockBridge: {
  pickSaveFolder?: () => void
} | null = null

vi.mock('../lib/tauri', () => ({
  api: {
    updateSettings: vi.fn().mockResolvedValue(undefined),
    redetectFfmpeg: vi.fn(),
    checkForUpdate: vi.fn().mockResolvedValue(null),
    setUiLang: vi.fn().mockResolvedValue(undefined),
  },
  formatOutputDirLabel: (dir: string) =>
    dir.startsWith('content://') ? 'Movies/Compressed' : dir,
  getAndroidBridge: () => mockBridge,
  isMobilePlatform: () => true,
}))

const BASE_SETTINGS: AppSettings = {
  maxConcurrent: 2,
  webCodec: 'h264',
  audioCodec: 'auto',
  autoSave: true,
  outputDir: null,
  stripMetadata: true,
  hwAccel: true,
  ffmpegDir: null,
  theme: 'dark',
  qualityMode: 'preset',
  quality: 70,
  targetSizeMb: null,
  resizeWidth: null,
  resizeHeight: null,
  keepAspect: true,
}

describe('SettingsDialog — Android folder picker & language switcher', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    localStorage.setItem('dropshrink.lang', 'en')
    mockBridge = null
    useAppStore.setState({
      settingsOpen: true,
      settings: BASE_SETTINGS,
      defaultOutputDir: 'Download/DropShrink',
      resourcePolicy: null,
      ffmpeg: null,
      appVersion: '0.8.0',
      toasts: [],
    })
  })

  afterEach(() => {
    cleanup()
    localStorage.removeItem('dropshrink.lang')
  })

  it('invokes Android bridge.pickSaveFolder with its receiver intact (no Illegal invocation)', async () => {
    let receivedThis: unknown = null
    const bridge = {
      pickSaveFolder(this: unknown) {
        receivedThis = this
      },
    }
    mockBridge = bridge

    render(
      <I18nProvider>
        <SettingsDialog />
      </I18nProvider>,
    )

    fireEvent.click(screen.getByRole('button', { name: /Choose folder/i }))
    expect(receivedThis).toBe(bridge)

    act(() => {
      window.dispatchEvent(
        new CustomEvent('dropshrink:android-folder-picked', {
          detail: {
            uri: 'content://com.android.externalstorage.documents/tree/primary%3AMovies%2FCompressed',
            label: 'Movies/Compressed',
          },
        }),
      )
    })

    await waitFor(() => {
      expect(screen.getByText('Movies/Compressed')).toBeTruthy()
    })
  })

  it('switches UI language between Persian, English, and Arabic with proper dir attribute', async () => {
    render(
      <I18nProvider>
        <SettingsDialog />
      </I18nProvider>,
    )

    expect(document.documentElement.lang).toBe('en')
    expect(document.documentElement.dir).toBe('ltr')

    fireEvent.click(screen.getByRole('button', { name: 'العربية' }))
    await waitFor(() => {
      expect(document.documentElement.lang).toBe('ar')
      expect(document.documentElement.dir).toBe('rtl')
    })

    fireEvent.click(screen.getByRole('button', { name: 'فارسی' }))
    await waitFor(() => {
      expect(document.documentElement.lang).toBe('fa')
      expect(document.documentElement.dir).toBe('rtl')
    })

    fireEvent.click(screen.getByRole('button', { name: 'English' }))
    await waitFor(() => {
      expect(document.documentElement.lang).toBe('en')
      expect(document.documentElement.dir).toBe('ltr')
    })
  })
})
