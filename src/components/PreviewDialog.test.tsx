// @vitest-environment jsdom
import React from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'

import { I18nProvider } from '../i18n'
import { useAppStore } from '../store/useAppStore'
import { PreviewDialog } from './PreviewDialog'
import type { Job } from '../types'

vi.mock('@tauri-apps/api/core', () => ({
  convertFileSrc: (path: string) => `asset://localhost/${encodeURIComponent(path)}`,
  invoke: vi.fn(),
}))

vi.mock('framer-motion', () => {
  const passthrough =
    (tag: string) =>
    (props: Record<string, unknown>): React.ReactElement => {
      const { initial, animate, exit, transition, layout, ...rest } = props
      return React.createElement(tag, rest)
    }
  return {
    motion: new Proxy(
      {},
      { get: (_target, tag: string) => passthrough(tag) },
    ),
    AnimatePresence: ({ children }: { children?: React.ReactNode }) => children,
  }
})

vi.mock('../lib/tauri', () => ({
  api: {
    preparePreview: vi.fn().mockResolvedValue(undefined),
    videoPreview: vi.fn(),
    cancelPreview: vi.fn().mockResolvedValue(undefined),
    setUiLang: vi.fn().mockResolvedValue(undefined),
  },
  getAndroidBridge: () => null,
}))

import { api } from '../lib/tauri'

function imageJob(overrides: Partial<Job> = {}): Job {
  return {
    id: 'img-1',
    inputPath: '/tmp/photo.png',
    outputPath: '/tmp/ds-photo.jpg',
    fileName: 'photo.png',
    kind: 'image',
    mode: 'compress',
    preset: 'telegram',
    targetFormat: null,
    inputSize: 2000,
    status: 'done',
    progress: 100,
    etaSecs: null,
    fps: null,
    kbps: null,
    outputSize: 600,
    error: null,
    warning: null,
    generation: 0,
    ...overrides,
  }
}

describe('PreviewDialog — accurate error classification', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    useAppStore.setState({
      lang: 'en',
      jobs: [],
      previewJobId: null,
    })
  })

  afterEach(() => {
    cleanup()
  })

  it('reports file_not_found when a previewed image was deleted instead of blaming asset protocol', async () => {
    vi.mocked(api.preparePreview).mockRejectedValueOnce(
      'file_not_found: /tmp/ds-photo.jpg',
    )
    useAppStore.setState({
      jobs: [imageJob()],
      previewJobId: 'img-1',
    })

    render(
      <I18nProvider>
        <PreviewDialog />
      </I18nProvider>,
    )

    await waitFor(() => {
      expect(screen.getByText(/File not found or inaccessible/)).toBeTruthy()
    })
    expect(screen.queryByText(/asset protocol/i)).toBeNull()
  })

  it('reports asset_scope_failed only when the backend asset protocol actually rejects the file', async () => {
    vi.mocked(api.preparePreview).mockRejectedValueOnce(
      'asset_scope_failed: /tmp/ds-photo.jpg (scope denied)',
    )
    useAppStore.setState({
      jobs: [imageJob()],
      previewJobId: 'img-1',
    })

    render(
      <I18nProvider>
        <PreviewDialog />
      </I18nProvider>,
    )

    await waitFor(() => {
      expect(
        screen.getByText(/Preview file access was rejected by the asset protocol/),
      ).toBeTruthy()
    })
  })

  it('reports a media decode/load error (not asset protocol) when <img> fails to decode corrupt bytes', async () => {
    vi.mocked(api.preparePreview).mockResolvedValueOnce(undefined)
    useAppStore.setState({
      jobs: [imageJob()],
      previewJobId: 'img-1',
    })

    render(
      <I18nProvider>
        <PreviewDialog />
      </I18nProvider>,
    )

    const img = await waitFor(() => screen.getByAltText('Original'))
    fireEvent.error(img)

    await waitFor(() => {
      expect(
        screen.getByText(/could not be loaded or decoded for preview/),
      ).toBeTruthy()
    })
    expect(screen.queryByText(/asset protocol/i)).toBeNull()
  })

  it('falls back from Android loopback URL to asset URL on video error and reports per-pane failure', async () => {
    vi.mocked(api.videoPreview).mockResolvedValueOnce({
      inputFirst: '/tmp/in-1.jpg',
      inputMiddle: '/tmp/in-2.jpg',
      outputFirst: '/tmp/out-1.jpg',
      outputMiddle: '/tmp/out-2.jpg',
      durationSecs: 5,
      width: 1280,
      height: 720,
    })
    useAppStore.setState({
      jobs: [
        imageJob({
          id: 'vid-1',
          kind: 'video',
          inputPath: '/cache/imports/clip.mp4',
          outputPath: '/cache/outputs/ds-clip.mp4',
          fileName: 'clip.mp4',
        }),
      ],
      previewJobId: 'vid-1',
    })

    const { container } = render(
      <I18nProvider>
        <PreviewDialog />
      </I18nProvider>,
    )

    const videos = await waitFor(() => {
      const els = container.querySelectorAll('video')
      expect(els.length).toBe(2)
      return els
    })
    fireEvent.error(videos[1])
    await waitFor(() => {
      const errMsg = screen.getByText(/could not be loaded or decoded for preview/)
      expect(errMsg.textContent).toContain('Compressed')
    })
  })
})
