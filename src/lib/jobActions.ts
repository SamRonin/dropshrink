import type { Job, JobStatus } from '../types'

/**
 * Pure decision matrix for the per-job actions shown on a FileCard.
 * Extracted from the component so the queue UX rules stay unit-testable.
 */
export interface JobActions {
  /** Cancel is offered for every non-terminal state, including probing. */
  canCancel: boolean
  canCompare: boolean
  canReveal: boolean
  canRetry: boolean
  canRemove: boolean
}

export function jobActions(
  job: Pick<Job, 'status' | 'outputSize' | 'outputPath'>,
): JobActions {
  const isFinished =
    job.status === 'done' || job.status === 'error' || job.status === 'canceled'
  // A "done" job without outputSize had its oversized output removed.
  const hasOutput = job.status === 'done' && job.outputSize != null
  return {
    canCancel:
      job.status === 'queued' ||
      job.status === 'probing' ||
      job.status === 'processing',
    canCompare: hasOutput && job.outputPath != null,
    canReveal: hasOutput && job.outputPath != null,
    canRetry: job.status === 'error' || job.status === 'canceled',
    canRemove: isFinished,
  }
}

/** Human-facing i18n keys per job status (kept in sync with the backend). */
export const STATUS_LABEL_KEYS: Record<JobStatus, string> = {
  queued: 'status.queued',
  probing: 'status.probing',
  processing: 'status.processing',
  done: 'status.done',
  error: 'status.error',
  canceled: 'status.canceled',
}

/**
 * Turn a backend error string into something displayable: known `error.*`
 * codes go through the translator (a trailing `: detail` section is kept, so
 * `error.encode_failed: <ffmpeg output>` stays readable); validation errors
 * carry a path after the colon (`unsupported_file: /path`).
 */
export function translateBackendError(
  message: string,
  t: (key: string) => string,
): string {
  const detailIndex = message.indexOf(': ')
  const code = detailIndex === -1 ? message : message.slice(0, detailIndex)
  if (code.startsWith('error.')) {
    const translated = t(code)
    return detailIndex === -1
      ? translated
      : `${translated}: ${message.slice(detailIndex + 2)}`
  }
  const unsupported = message.match(/^unsupported_file: (.+)$/)
  if (unsupported) {
    return `${t('error.unsupported_file')} — ${unsupported[1]}`
  }
  const notFound = message.match(/^file_not_found: (.+)$/)
  if (notFound) {
    return `${t('error.file_not_found')} — ${notFound[1]}`
  }
  return message
}
