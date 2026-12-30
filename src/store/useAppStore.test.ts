import { beforeEach, describe, expect, it } from 'vitest'

import {
  activeJobCount,
  finishedJobCount,
  startableJobCount,
  useAppStore,
} from './useAppStore'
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

function resetStore(jobs: Job[] = []) {
  useAppStore.setState({
    jobs,
    jobProgress: {},
    isDragging: false,
    previewJobId: null,
    settingsOpen: false,
    settings: null,
    ffmpeg: null,
    toasts: [],
  })
}

describe('useAppStore — queue', () => {
  beforeEach(() => resetStore())

  it('addJobs appends and de-duplicates by id', () => {
    const first = job({ id: 'a' })
    const second = job({ id: 'b' })
    const { addJobs } = useAppStore.getState()
    addJobs([first, second])
    addJobs([job({ id: 'b' }), job({ id: 'c' })])
    expect(useAppStore.getState().jobs.map((j) => j.id)).toEqual(['a', 'b', 'c'])
  })

  it('applyUpdate merges only provided fields', () => {
    resetStore([
      job({
        id: 'a',
        status: 'processing',
        progress: 10,
        etaSecs: 30,
        fps: 12,
        kbps: 800,
        warning: 'warning.hw_fallback',
      }),
    ])
    useAppStore.getState().applyUpdate({ id: 'a', progress: 42 })
    let current = useAppStore.getState().jobs[0]
    expect(current.progress).toBe(42)
    expect(current.status).toBe('processing') // untouched
    expect(current.etaSecs).toBe(30) // untouched
    expect(current.warning).toBe('warning.hw_fallback') // untouched

    // `null` explicitly clears a field.
    useAppStore.getState().applyUpdate({ id: 'a', etaSecs: null, warning: null })
    current = useAppStore.getState().jobs[0]
    expect(current.etaSecs).toBeNull()
    expect(current.warning).toBeNull()
  })

  it('applyUpdate ignores updates for unknown (removed) jobs', () => {
    resetStore([])
    useAppStore.getState().applyUpdate({ id: 'ghost', status: 'processing' })
    expect(useAppStore.getState().jobs).toHaveLength(0)
  })

  it('applyUpdate never un-finishes a finished job', () => {
    resetStore([job({ id: 'a', status: 'canceled' })])
    // A late progress tick must not resurrect the canceled card.
    useAppStore.getState().applyUpdate({ id: 'a', status: 'processing', progress: 50 })
    expect(useAppStore.getState().jobs[0].status).toBe('canceled')
    expect(useAppStore.getState().jobs[0].progress).toBeNull()

    // Terminal → terminal stays allowed (final error of a canceled run).
    useAppStore.getState().applyUpdate({ id: 'a', status: 'error', error: 'error.encode_failed' })
    expect(useAppStore.getState().jobs[0].status).toBe('error')
    expect(useAppStore.getState().jobs[0].error).toBe('error.encode_failed')
  })

  // --- Generation guard -------------------------------------------------------

  it('applyUpdate rejects events from an older generation (stale retry worker)', () => {
    resetStore([job({ id: 'a', status: 'queued', generation: 1 })])
    // The old attempt (generation 0) was superseded by a retry — its terminal
    // event must not repaint the fresh attempt.
    useAppStore.getState().applyUpdate({
      id: 'a',
      generation: 0,
      status: 'error',
      error: 'error.canceled',
    })
    expect(useAppStore.getState().jobs[0].status).toBe('queued')
    expect(useAppStore.getState().jobs[0].error).toBeNull()
    // A stale progress tick is equally inert.
    useAppStore.getState().applyUpdate({ id: 'a', generation: 0, progress: 77 })
    expect(useAppStore.getState().jobs[0].progress).toBeNull()
  })

  it('applyUpdate adopts a newer generation and resets stale fields', () => {
    resetStore([
      job({
        id: 'a',
        status: 'error',
        error: 'error.encode_failed',
        progress: 40,
        outputPath: '/tmp/old.mp4',
        generation: 0,
      }),
    ])
    // The backend retry announces the fresh attempt with a bumped generation.
    useAppStore.getState().applyUpdate({
      id: 'a',
      generation: 1,
      status: 'queued',
      progress: null,
      error: null,
    })
    const current = useAppStore.getState().jobs[0]
    expect(current.generation).toBe(1)
    expect(current.status).toBe('queued')
    expect(current.error).toBeNull()
    expect(current.progress).toBeNull()
  })

  it('a fast-finished job never loses its final state (enqueue → immediate update)', () => {
    // Regression for the enqueue race: the job is registered in the store
    // first (two-phase start), so the very next event — even the final one of
    // an instantly finished file — must land on the visible card.
    resetStore([])
    const newJob = job({ id: 'fast', status: 'queued' })
    useAppStore.getState().addJobs([newJob])
    useAppStore.getState().applyUpdate({
      id: 'fast',
      status: 'done',
      progress: 100,
      outputSize: 200,
      outputPath: '/tmp/ds-clip.mp4',
    })
    const current = useAppStore.getState().jobs[0]
    expect(current.status).toBe('done')
    expect(current.progress).toBe(100)
    expect(current.outputSize).toBe(200)
  })

  it('canceling keeps the card active and is not finished', () => {
    resetStore([job({ id: 'a', status: 'canceling' })])
    const jobs = useAppStore.getState().jobs
    expect(activeJobCount(jobs)).toBe(1)
    expect(finishedJobCount(jobs)).toBe(0)
  })

  it('removeJobs drops several cards at once', () => {
    resetStore([job({ id: 'a' }), job({ id: 'b' }), job({ id: 'c' })])
    useAppStore.getState().removeJobs(['a', 'c'])
    expect(useAppStore.getState().jobs.map((j) => j.id)).toEqual(['b'])
  })

  it('resetJob returns a finished job to the queued state', () => {
    resetStore([
      job({
        id: 'a',
        status: 'error',
        error: 'error.encode_failed',
        outputPath: '/tmp/out.mp4',
        outputSize: 900,
        progress: 44,
      }),
    ])
    useAppStore.getState().resetJob('a')
    const reset = useAppStore.getState().jobs[0]
    expect(reset.status).toBe('queued')
    expect(reset.error).toBeNull()
    expect(reset.progress).toBeNull()
    expect(reset.outputPath).toBeNull()
    expect(reset.outputSize).toBeNull()
    expect(reset.fileName).toBe('clip.mp4') // identity fields stay
  })

  it('removeJob and clearFinished only touch their targets', () => {
    resetStore([
      job({ id: 'done', status: 'done', outputSize: 500 }),
      job({ id: 'failed', status: 'error' }),
      job({ id: 'active', status: 'processing' }),
    ])
    useAppStore.getState().removeJob('done')
    expect(useAppStore.getState().jobs.map((j) => j.id)).toEqual(['failed', 'active'])

    useAppStore.getState().clearFinished()
    expect(useAppStore.getState().jobs.map((j) => j.id)).toEqual(['active'])
  })
})

describe('useAppStore — selectors', () => {
  beforeEach(() => resetStore())

  it('startableJobCount counts both ready and importing jobs', () => {
    resetStore([
      job({ id: '1', status: 'ready' }),
      job({ id: '2', status: 'importing' }),
      job({ id: '3', status: 'queued' }),
      job({ id: '4', status: 'processing' }),
      job({ id: '5', status: 'done', outputSize: 10 }),
      job({ id: '6', status: 'canceled' }),
    ])
    const jobs = useAppStore.getState().jobs
    expect(startableJobCount(jobs)).toBe(2)
  })

  it('activeJobCount counts queued, probing and processing', () => {
    resetStore([
      job({ id: '1', status: 'queued' }),
      job({ id: '2', status: 'probing' }),
      job({ id: '3', status: 'processing' }),
      job({ id: '4', status: 'done', outputSize: 10 }),
      job({ id: '5', status: 'canceled' }),
    ])
    const jobs = useAppStore.getState().jobs
    expect(activeJobCount(jobs)).toBe(3)
    expect(finishedJobCount(jobs)).toBe(2)
  })
})

describe('useAppStore — toasts', () => {
  beforeEach(() => resetStore())

  it('applyProgressBatch updates jobProgress without recreating jobs array', () => {
    resetStore([job({ id: 'a', status: 'processing', generation: 1 })])
    const jobsBefore = useAppStore.getState().jobs
    useAppStore.getState().applyProgressBatch([
      { id: 'a', generation: 1, progress: 35, etaSecs: 10, fps: 30, kbps: 1200 },
      // Stale generation must be ignored.
      { id: 'a', generation: 0, progress: 99 },
    ])
    const state = useAppStore.getState()
    expect(state.jobs).toBe(jobsBefore)
    expect(state.jobProgress.a).toEqual({
      progress: 35,
      etaSecs: 10,
      fps: 30,
      kbps: 1200,
    })
  })

  it('keeps at most the last four toasts and dismisses by id', () => {
    const { toast, dismissToast } = useAppStore.getState()
    toast('info', '1')
    toast('info', '2')
    toast('info', '3')
    toast('info', '4')
    toast('info', '5')
    let toasts = useAppStore.getState().toasts
    expect(toasts).toHaveLength(4)
    expect(toasts.map((t) => t.message)).toEqual(['2', '3', '4', '5'])

    dismissToast(toasts[0].id)
    toasts = useAppStore.getState().toasts
    expect(toasts).toHaveLength(3)
    expect(toasts.map((t) => t.message)).toEqual(['3', '4', '5'])
  })
})
