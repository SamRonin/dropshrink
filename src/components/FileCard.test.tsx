// @vitest-environment jsdom
import React from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'

import { I18nProvider } from '../i18n'
import { useAppStore } from '../store/useAppStore'
import { FileCard } from './FileCard'
import type { Job } from '../types'

// framer-motion layout animations are irrelevant here — pass elements through.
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
    startJobs: vi.fn().mockResolvedValue(undefined),
    cancelJob: vi.fn().mockResolvedValue(undefined),
    retryJob: vi.fn().mockResolvedValue(null),
    removeJob: vi.fn().mockResolvedValue(undefined),
    revealPath: vi.fn().mockResolvedValue(undefined),
    setUiLang: vi.fn().mockResolvedValue(undefined),
  },
  fileExtension: (path: string) => path.split('.').pop() ?? '',
  isMobilePlatform: () => false,
  startAndroidServiceIfAvailable: vi.fn(),
}))

import { api } from '../lib/tauri'

function job(overrides: Partial<Job> = {}): Job {
  return {
    id: 'job-1',
    inputPath: '/tmp/clip.mp4',
    outputPath: null,
    fileName: 'clip.mp4',
    kind: 'video',
    mode: 'compress',
    preset: 'telegram',
    targetFormat: null,
    inputSize: 1000,
    status: 'queued',
    progress: null,
    etaSecs: null,
    fps: null,
    kbps: null,
    outputSize: null,
    error: null,
    warning: null,
    generation: 0,
    ...overrides,
  }
}

function renderCard(current: Job) {
  useAppStore.setState({ jobs: [current], toasts: [] })
  return render(
    <I18nProvider>
      <FileCard job={current} />
    </I18nProvider>,
  )
}

const startBtn = () => screen.queryByRole('button', { name: 'Start' })
const cancelBtn = () => screen.queryByRole('button', { name: 'Cancel job' })
const retryBtn = () => screen.queryByRole('button', { name: 'Retry' })
const removeBtn = () => screen.queryByRole('button', { name: 'Remove from list' })

beforeEach(() => {
  vi.clearAllMocks()
  cleanup()
})

describe('FileCard — action visibility per status', () => {
  it('shows start and remove for a ready job', () => {
    renderCard(job({ status: 'ready' }))
    expect(startBtn()).not.toBeNull()
    expect(removeBtn()).not.toBeNull()
    expect(cancelBtn()).toBeNull()
    expect(screen.getByText('Ready')).not.toBeNull()
  })

  it('shows a cancel button while probing (cancel during probing is supported)', () => {
    renderCard(job({ status: 'probing' }))
    expect(cancelBtn()).not.toBeNull()
    expect(retryBtn()).toBeNull()
    expect(removeBtn()).toBeNull()
    expect(screen.getByText('Inspecting')).not.toBeNull()
  })

  it('shows a cancel button while queued and processing', () => {
    renderCard(job({ status: 'queued' }))
    expect(cancelBtn()).not.toBeNull()
    cleanup()

    renderCard(job({ status: 'processing', progress: 25 }))
    expect(cancelBtn()).not.toBeNull()
    expect(screen.getByText('25%')).not.toBeNull()
  })

  it('shows retry and remove for a canceled job, but no cancel', () => {
    renderCard(job({ status: 'canceled' }))
    expect(cancelBtn()).toBeNull()
    expect(retryBtn()).not.toBeNull()
    expect(removeBtn()).not.toBeNull()
  })

  it('shows remove but neither cancel nor retry for a done job', () => {
    renderCard(job({ status: 'done', outputSize: 400, outputPath: '/tmp/ds-clip.mp4' }))
    expect(cancelBtn()).toBeNull()
    expect(retryBtn()).toBeNull()
    expect(removeBtn()).not.toBeNull()
    expect(screen.getByText('60% smaller')).not.toBeNull()
  })
})

describe('FileCard — wiring actions to the backend', () => {
  it('cancel calls the backend for a probing job', () => {
    renderCard(job({ status: 'probing' }))
    fireEvent.click(cancelBtn()!)
    expect(api.cancelJob).toHaveBeenCalledWith('job-1')
  })

  it('remove syncs the backend registry before dropping the card', async () => {
    renderCard(job({ status: 'error', error: 'error.encode_failed' }))
    fireEvent.click(removeBtn()!)
    await vi.waitFor(() => {
      expect(api.removeJob).toHaveBeenCalledWith('job-1')
    })
    // The store drops the card once the backend confirmed.
    await vi.waitFor(() => {
      expect(useAppStore.getState().jobs).toHaveLength(0)
    })
  })

  it('retry resets the finished job to queued in the store', async () => {
    renderCard(job({ status: 'canceled' }))
    fireEvent.click(retryBtn()!)
    await vi.waitFor(() => {
      expect(api.retryJob).toHaveBeenCalledWith('job-1')
    })
    await vi.waitFor(() => {
      expect(useAppStore.getState().jobs[0].status).toBe('queued')
    })
  })

  it('a backend rejection surfaces as a translated toast', async () => {
    vi.mocked(api.removeJob).mockRejectedValueOnce('error.job_active')
    renderCard(job({ status: 'error' }))
    fireEvent.click(removeBtn()!)
    await vi.waitFor(() => {
      expect(useAppStore.getState().toasts[0]?.message).toBe(
        'This job is still running and cannot be removed or retried yet',
      )
    })
    // The card stays visible because the backend refused the removal.
    expect(useAppStore.getState().jobs).toHaveLength(1)
  })
})
