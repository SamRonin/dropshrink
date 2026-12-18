/**
 * Subtle tactile feedback on mobile devices where the Vibration API is
 * available. Silently no-ops on desktop or unsupported browsers.
 */
export function hapticTap(durationMs = 8): void {
  if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
    try {
      navigator.vibrate(durationMs)
    } catch {
      /* ignore */
    }
  }
}

export function hapticSuccess(): void {
  if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
    try {
      navigator.vibrate([10, 30, 14])
    } catch {
      /* ignore */
    }
  }
}
