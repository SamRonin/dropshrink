// @vitest-environment jsdom
import React from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'

import { I18nProvider } from '../i18n'
import { useAppStore } from '../store/useAppStore'
import { UpdateDialog } from './UpdateDialog'
import type { UpdateInfo } from '../types'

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

vi.mock('@tauri-apps/plugin-opener', () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}))

vi.mock('../lib/tauri', () => ({
  api: {
    downloadAndInstallUpdate: vi.fn(),
    setUiLang: vi.fn().mockResolvedValue(undefined),
  },
  getAndroidBridge: () => null,
  isOfficialReleaseUrl: (url: string) =>
    url.startsWith('https://github.com/SamRonin/dropshrink/releases/'),
  listenUpdateProgress: vi.fn().mockResolvedValue(() => undefined),
}))

import { api } from '../lib/tauri'

const sampleUpdate: UpdateInfo = {
  version: '0.9.0',
  currentVersion: '0.8.0',
  releaseNotes: 'Test notes',
  releaseUrl: 'https://github.com/SamRonin/dropshrink/releases/tag/v0.9.0',
  assetName: 'DropShrink_0.9.0_arm64.apk',
  assetUrl:
    'https://github.com/SamRonin/dropshrink/releases/download/v0.9.0/DropShrink_0.9.0_arm64.apk',
  assetSize: 123456,
  assetSha256: '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef',
}

describe('UpdateDialog — Escape & Back button behavior', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    useAppStore.setState({
      lang: 'en',
      updateInfo: sampleUpdate,
      updateModalOpen: true,
      toasts: [],
    })
  })

  afterEach(() => {
    cleanup()
  })

  it('closes UpdateDialog on Escape / Android Back event when idle', async () => {
    render(
      <I18nProvider>
        <UpdateDialog />
      </I18nProvider>,
    )
    expect(screen.getByRole('dialog')).toBeTruthy()
    fireEvent.keyDown(window, { key: 'Escape' })
    await waitFor(() => {
      expect(useAppStore.getState().updateModalOpen).toBe(false)
    })
  })

  it('keeps UpdateDialog open on Escape / Back while an update download is active', async () => {
    let resolveInstall: () => void = () => undefined
    vi.mocked(api.downloadAndInstallUpdate).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveInstall = () => resolve({ action: 'android_install', path: '/cache/a.apk' })
        }),
    )

    render(
      <I18nProvider>
        <UpdateDialog />
      </I18nProvider>,
    )

    fireEvent.click(screen.getByRole('button', { name: /Download & update/i }))
    await waitFor(() => {
      expect(api.downloadAndInstallUpdate).toHaveBeenCalledTimes(1)
    })

    fireEvent.keyDown(window, { key: 'Escape' })
    expect(useAppStore.getState().updateModalOpen).toBe(true)

    resolveInstall()
    await waitFor(() => {
      expect(screen.getByRole('button', { name: /Later/i }).hasAttribute('disabled')).toBe(false)
    })
  })

  it('renders Markdown release notes summary instead of raw syntax', () => {
    useAppStore.setState({
      updateInfo: {
        ...sampleUpdate,
        releaseNotes: '## Summary\n- **Smaller** installers with `ffmpeg`',
      },
      updateModalOpen: true,
    })
    render(
      <I18nProvider>
        <UpdateDialog />
      </I18nProvider>,
    )
    expect(screen.getByText('Summary')).toBeTruthy()
    expect(screen.getByText('Smaller').tagName).toBe('STRONG')
    expect(screen.getByText('ffmpeg').tagName).toBe('CODE')
  })
})
