import { describe, expect, it } from 'vitest'

import { jobActions, STATUS_LABEL_KEYS, translateBackendError } from './jobActions'
import type { Job } from '../types'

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

describe('jobActions — per status matrix', () => {
  it('offers start and remove (not cancel) for ready jobs', () => {
    const actions = jobActions(job({ status: 'ready' }))
    expect(actions.canStart).toBe(true)
    expect(actions.canRemove).toBe(true)
    expect(actions.canCancel).toBe(false)
    expect(actions.canRetry).toBe(false)
    expect(actions.canCompare).toBe(false)
  })

  it('offers cancel for every active state, including importing and probing', () => {
    for (const status of ['importing', 'queued', 'probing', 'processing'] as const) {
      const actions = jobActions(job({ status }))
      expect(actions.canStart, status).toBe(false)
      expect(actions.canCancel, status).toBe(true)
      expect(actions.canRemove, status).toBe(false)
      expect(actions.canRetry, status).toBe(false)
      expect(actions.canCompare, status).toBe(false)
    }
  })

  it('offers retry and removal for failed jobs', () => {
    const actions = jobActions(job({ status: 'error' }))
    expect(actions.canRetry).toBe(true)
    expect(actions.canRemove).toBe(true)
    expect(actions.canCancel).toBe(false)
    expect(actions.canReveal).toBe(false)
    expect(actions.canCompare).toBe(false)
  })

  it('offers retry, removal, reveal and compare for canceled jobs', () => {
    const actions = jobActions(
      job({ status: 'canceled', outputPath: '/tmp/ds-clip.mp4', outputSize: 500 }),
    )
    expect(actions.canRetry).toBe(true)
    expect(actions.canRemove).toBe(true)
    expect(actions.canCancel).toBe(false)
    // A canceled job has no verified output → no reveal/compare.
    expect(actions.canReveal).toBe(false)
    expect(actions.canCompare).toBe(false)
  })

  it('offers reveal/compare only for done jobs with a real output', () => {
    const full = jobActions(
      job({ status: 'done', outputPath: '/tmp/ds-clip.mp4', outputSize: 500 }),
    )
    expect(full.canCancel).toBe(false)
    expect(full.canRemove).toBe(true)
    expect(full.canReveal).toBe(true)
    expect(full.canCompare).toBe(true)
    expect(full.canRetry).toBe(false)

    // "Done" without outputSize means the oversized output was removed.
    const withoutOutput = jobActions(job({ status: 'done', outputSize: null }))
    expect(withoutOutput.canReveal).toBe(false)
    expect(withoutOutput.canCompare).toBe(false)
    expect(withoutOutput.canRemove).toBe(true)
  })
})

describe('STATUS_LABEL_KEYS', () => {
  it('covers every job status exactly once', () => {
    const statuses: Job['status'][] = [
      'importing',
      'ready',
      'queued',
      'probing',
      'processing',
      'canceling',
      'done',
      'error',
      'canceled',
    ]
    expect(Object.keys(STATUS_LABEL_KEYS).sort()).toEqual([...statuses].sort())
    for (const status of statuses) {
      expect(STATUS_LABEL_KEYS[status]).toMatch(new RegExp(`^status\\.${status}$`))
    }
  })
})

describe('translateBackendError', () => {
  const t = (key: string) => `«${key}»`

  it('translates known error.* codes', () => {
    expect(translateBackendError('error.canceled', t)).toBe('«error.canceled»')
    expect(translateBackendError('error.ffmpeg_missing', t)).toBe('«error.ffmpeg_missing»')
  })

  it('keeps the detail of error.* messages with a trailing context', () => {
    expect(translateBackendError('error.encode_failed: Invalid data', t)).toBe(
      '«error.encode_failed»: Invalid data',
    )
  })

  it('adds the offending path to validation and asset protocol errors', () => {
    expect(translateBackendError('unsupported_file: /movies/e.exe', t)).toBe(
      '«error.unsupported_file» — /movies/e.exe',
    )
    expect(translateBackendError('file_not_found: C:\\missing.mp4', t)).toBe(
      '«error.file_not_found» — C:\\missing.mp4',
    )
    expect(translateBackendError('asset_scope_failed: /tmp/out.mp4 (denied)', t)).toBe(
      '«error.asset_scope» — /tmp/out.mp4 (denied)',
    )
  })

  it('passes raw messages through untouched', () => {
    expect(translateBackendError('spawn_failed: boom', t)).toBe('spawn_failed: boom')
    expect(translateBackendError('path_not_found: /tmp/x', t)).toBe('path_not_found: /tmp/x')
  })
})
