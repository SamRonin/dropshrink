// @vitest-environment jsdom
import React from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'

import { I18nProvider } from '../i18n'
import { useAppStore } from '../store/useAppStore'
import { QueueList } from './QueueList'
import type { Job } from '../types'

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

vi.mock('../lib/tauri', () => ({
  api: {
    startJobs: vi.fn().mockResolvedValue(undefined),
    clearFinishedJobs: vi.fn().mockResolvedValue(0),
    cancelJob: vi.fn().mockResolvedValue(undefined),
    retryJob: vi.fn().mockResolvedValue(null),
    removeJob: vi.fn().mockResolvedValue(undefined),
    revealPath: vi.fn().mockResolvedValue(undefined),
  },
  fileExtension: (path: string) => path.split('.').pop() ?? '',
  isMobilePlatform: () => false,
}))

import { api } from '../lib/tauri'

function job(overrides: Partial<Job> = {}): Job {
  return {
    id: 'job-1',
    inputPath: '/tmp/clip.mp4',
    outputPath: null,
    fileName: 'clip.mp4',
    kind: 'video',
    preset: 'telegram',
    inputSize: 1000,
    status: 'ready',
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

// jsdom reports en-US, so the provider renders the English dictionary.
const startAllLabel = () => 'Start all'

describe('QueueList — Start all', () => {
  beforeEach(() => {
    cleanup()
    vi.clearAllMocks()
    useAppStore.setState({ jobs: [], toasts: [], earlyUpdates: {} })
  })

  it('starts ready and still-importing jobs together', () => {
    useAppStore.setState({
      jobs: [
        job({ id: 'ready-1', status: 'ready' }),
        job({ id: 'importing-1', status: 'importing' }),
        job({ id: 'queued-1', status: 'queued' }),
      ],
    })
    render(
      <I18nProvider>
        <QueueList />
      </I18nProvider>,
    )
    fireEvent.click(screen.getByText(startAllLabel()))
    expect(api.startJobs).toHaveBeenCalledTimes(1)
    expect(api.startJobs).toHaveBeenCalledWith(['ready-1', 'importing-1'])
  })

  it('shows Start all while only importing jobs exist', () => {
    useAppStore.setState({ jobs: [job({ id: 'imp', status: 'importing' })] })
    render(
      <I18nProvider>
        <QueueList />
      </I18nProvider>,
    )
    expect(screen.getByText(startAllLabel())).toBeTruthy()
  })
})
