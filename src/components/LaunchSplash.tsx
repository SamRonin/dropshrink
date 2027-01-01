import { useCallback, useEffect, useRef, useState } from 'react'

import { useI18n } from '../i18n'

/**
 * Exact canonical DropShrink chevron paths copied verbatim from BrandMark.tsx
 * and assets/logo-mark.svg (viewBox="0 0 1024 1024"). Do NOT alter coordinates.
 */
const CHEVRON_TOP_LEFT =
  'M144.0 226.0 Q144.0 162.0 208.0 162.0 L372.4 162.0 Q396.0 162.0 412.9 178.5 L464.5 228.9 Q482.0 246.0 482.0 270.4 L482.0 356.2 Q482.0 416.0 440.7 372.7 L359.7 288.0 Q352.0 280.0 340.9 280.0 L292.0 280.0 Q266.0 280.0 266.0 306.0 L266.0 344.8 Q266.0 356.0 274.2 363.7 L360.0 444.5 Q404.0 486.0 343.5 486.0 L249.5 486.0 Q228.0 486.0 211.7 472.0 L164.3 431.4 Q144.0 414.0 144.0 387.3 Z'
const CHEVRON_TOP_RIGHT =
  'M880.0 226.0 Q880.0 162.0 816.0 162.0 L651.6 162.0 Q628.0 162.0 611.1 178.5 L559.5 228.9 Q542.0 246.0 542.0 270.4 L542.0 356.2 Q542.0 416.0 583.3 372.7 L664.3 288.0 Q672.0 280.0 683.1 280.0 L732.0 280.0 Q758.0 280.0 758.0 306.0 L758.0 344.8 Q758.0 356.0 749.8 363.7 L664.0 444.5 Q620.0 486.0 680.5 486.0 L774.5 486.0 Q796.0 486.0 812.3 472.0 L859.7 431.4 Q880.0 414.0 880.0 387.3 Z'
const CHEVRON_BOTTOM_LEFT =
  'M144.0 798.0 Q144.0 862.0 208.0 862.0 L372.4 862.0 Q396.0 862.0 412.9 845.5 L464.5 795.1 Q482.0 778.0 482.0 753.6 L482.0 667.8 Q482.0 608.0 440.7 651.3 L359.7 736.0 Q352.0 744.0 340.9 744.0 L292.0 744.0 Q266.0 744.0 266.0 718.0 L266.0 679.2 Q266.0 668.0 274.2 660.3 L360.0 579.5 Q404.0 538.0 343.5 538.0 L249.5 538.0 Q228.0 538.0 211.7 552.0 L164.3 592.6 Q144.0 610.0 144.0 636.7 Z'
const CHEVRON_BOTTOM_RIGHT =
  'M880.0 798.0 Q880.0 862.0 816.0 862.0 L651.6 862.0 Q628.0 862.0 611.1 845.5 L559.5 795.1 Q542.0 778.0 542.0 753.6 L542.0 667.8 Q542.0 608.0 583.3 651.3 L664.3 736.0 Q672.0 744.0 683.1 744.0 L732.0 744.0 Q758.0 744.0 758.0 718.0 L758.0 679.2 Q758.0 668.0 749.8 660.3 L664.0 579.5 Q620.0 538.0 680.5 538.0 L774.5 538.0 Q796.0 538.0 812.3 552.0 L859.7 592.6 Q880.0 610.0 880.0 636.7 Z'

/**
 * Closed rounded-square outline in 512×512 stage coordinates matching the
 * scaled 320×320 canonical squircle (x=96..416, y=96..416, r=73.75), starting
 * at top-center (256, 96) and tracing clockwise for rim-trace & rim-glint strokes.
 */
const SQUIRCLE_RIM_PATH =
  'M 256 96 L 342.25 96 A 73.75 73.75 0 0 1 416 169.75 L 416 342.25 A 73.75 73.75 0 0 1 342.25 416 L 169.75 416 A 73.75 73.75 0 0 1 96 342.25 L 96 169.75 A 73.75 73.75 0 0 1 169.75 96 Z'

/**
 * Four diagonal reticle bracket arcs (±14° span at 45°/135°/225°/315°, r=216)
 * centered around (256, 256) in the 512×512 stage.
 */
const RETICLE_ARCS = [
  'M 441.15 367.25 A 216 216 0 0 1 367.25 441.15',
  'M 144.75 441.15 A 216 216 0 0 1 70.85 367.25',
  'M 70.85 144.75 A 216 216 0 0 1 144.75 70.85',
  'M 367.25 70.85 A 216 216 0 0 1 441.15 144.75',
]

/** Master timeline durations aligned with motion-spec.md (ms). */
const SPLASH_HOLD_END_MS = 1700
const SPLASH_EXIT_MS = 380
const SPLASH_SKIP_EXIT_MS = 220
const REDUCED_HOLD_MS = 220
const REDUCED_EXIT_MS = 180

type SplashPhase = 'playing' | 'exiting' | 'skipping'

function detectReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false
  }
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

export interface LaunchSplashProps {
  /** Called exactly once when the splash finishes exiting and unmounts. */
  onComplete?: () => void
}

/**
 * Precision Compression launch splash built around the canonical DropShrink mark.
 * Animates only GPU-composited properties (`transform`, `opacity`, and SVG
 * `stroke-dashoffset`), respects dark/light CSS variables and RTL/LTR locales,
 * avoids mobile `backdrop-blur`, supports click/key skip, and honors
 * `prefers-reduced-motion: reduce` via JS timers.
 */
export function LaunchSplash({ onComplete }: LaunchSplashProps) {
  const { t } = useI18n()
  const [reducedMotion] = useState<boolean>(detectReducedMotion)
  const [phase, setPhase] = useState<SplashPhase>('playing')
  const [dismissed, setDismissed] = useState(false)

  const onCompleteRef = useRef(onComplete)
  onCompleteRef.current = onComplete

  const exitTimerRef = useRef<number | null>(null)
  const finishTimerRef = useRef<number | null>(null)
  const exitingRef = useRef(false)
  const completedRef = useRef(false)

  const clearTimers = useCallback(() => {
    if (exitTimerRef.current !== null) {
      window.clearTimeout(exitTimerRef.current)
      exitTimerRef.current = null
    }
    if (finishTimerRef.current !== null) {
      window.clearTimeout(finishTimerRef.current)
      finishTimerRef.current = null
    }
  }, [])

  const finishOnce = useCallback(() => {
    if (completedRef.current) return
    completedRef.current = true
    clearTimers()
    setDismissed(true)
    onCompleteRef.current?.()
  }, [clearTimers])

  const beginExit = useCallback(
    (mode: 'exiting' | 'skipping', durationMs: number) => {
      if (exitingRef.current || completedRef.current) return
      exitingRef.current = true
      clearTimers()
      setPhase(mode)
      finishTimerRef.current = window.setTimeout(finishOnce, durationMs)
    },
    [clearTimers, finishOnce],
  )

  const triggerSkip = useCallback(() => {
    beginExit('skipping', reducedMotion ? REDUCED_EXIT_MS : SPLASH_SKIP_EXIT_MS)
  }, [beginExit, reducedMotion])

  // Single mount lifecycle: never restarts when theme/language/store change.
  useEffect(() => {
    const holdMs = reducedMotion ? REDUCED_HOLD_MS : SPLASH_HOLD_END_MS
    const exitMs = reducedMotion ? REDUCED_EXIT_MS : SPLASH_EXIT_MS

    exitTimerRef.current = window.setTimeout(() => {
      beginExit('exiting', exitMs)
    }, holdMs)

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' || event.key === 'Enter' || event.key === ' ') {
        event.preventDefault()
        event.stopPropagation()
        triggerSkip()
      }
    }

    window.addEventListener('keydown', onKeyDown, { capture: true })

    return () => {
      clearTimers()
      window.removeEventListener('keydown', onKeyDown, { capture: true })
    }
  }, [beginExit, clearTimers, reducedMotion, triggerSkip])

  if (dismissed) {
    return null
  }

  const rootClassName = [
    'launch-splash fixed inset-0 z-[100] flex cursor-pointer select-none flex-col items-center justify-center overflow-hidden bg-ink-950 p-6 pb-[calc(env(safe-area-inset-bottom)+1.5rem)] pt-[calc(env(safe-area-inset-top)+1.5rem)]',
    reducedMotion ? 'launch-splash--reduced' : '',
    phase === 'exiting' ? 'launch-splash--exiting' : '',
    phase === 'skipping' ? 'launch-splash--skipping' : '',
  ]
    .filter(Boolean)
    .join(' ')

  return (
    <div
      data-testid="launch-splash"
      data-reduced-motion={reducedMotion ? 'true' : undefined}
      role="dialog"
      aria-modal="true"
      aria-label={t('app.name')}
      tabIndex={-1}
      className={rootClassName}
      onClick={triggerSkip}
    >
      <div className="relative flex flex-col items-center">
        {/* Stage: 224px mobile / 256px desktop, housing aura, reticle, shockwaves, and exact canonical mark */}
        <div className="relative flex h-[224px] w-[224px] items-center justify-center sm:h-[256px] sm:w-[256px]">
          {/* Ambient radial mint aura (CSS gradient only — zero backdrop-blur) */}
          <div
            aria-hidden="true"
            className="launch-splash__aura pointer-events-none absolute -inset-6 rounded-full"
          />

          {/* Outer optical precision layer (512×512 coordinate space) */}
          {!reducedMotion && (
            <svg
              aria-hidden="true"
              viewBox="0 0 512 512"
              fill="none"
              className="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
            >
              {/* Primary & echo compression shockwave rings (scale-composited with non-scaling stroke) */}
              <circle
                cx="256"
                cy="256"
                r="140"
                stroke="var(--splash-stroke)"
                strokeWidth="1.5"
                vectorEffect="non-scaling-stroke"
                className="launch-splash__shockwave-primary"
              />
              <circle
                cx="256"
                cy="256"
                r="120"
                stroke="var(--splash-stroke)"
                strokeWidth="0.9"
                vectorEffect="non-scaling-stroke"
                className="launch-splash__shockwave-echo"
              />

              {/* Guide ring & 4 corner reticle bracket arcs */}
              <g className="launch-splash__reticle">
                <circle
                  cx="256"
                  cy="256"
                  r="216"
                  stroke="var(--splash-stroke)"
                  strokeWidth="1"
                  className="launch-splash__guide-ring"
                />
                {RETICLE_ARCS.map((d) => (
                  <path
                    key={d}
                    d={d}
                    pathLength={100}
                    stroke="var(--splash-stroke)"
                    strokeWidth="2"
                    strokeLinecap="round"
                    className="launch-splash__reticle-arc"
                  />
                ))}
              </g>
            </svg>
          )}

          {/* Canonical 320/512 (62.5%) squircle mark wrapper — pure HTML transform for GPU compositing */}
          <div className="launch-splash__mark-scale relative h-[62.5%] w-[62.5%]">
            <svg
              viewBox="0 0 1024 1024"
              role="img"
              aria-hidden="true"
              className="h-full w-full"
            >
              {!reducedMotion && (
                <defs>
                  <radialGradient id="ls-core-halo" cx="50%" cy="50%" r="50%">
                    <stop offset="0%" stopColor="#9EFFEA" stopOpacity="0.9" />
                    <stop offset="45%" stopColor="#3DF9CA" stopOpacity="0.45" />
                    <stop offset="100%" stopColor="#3DF9CA" stopOpacity="0" />
                  </radialGradient>
                </defs>
              )}

              {/* Canonical dark squircle chassis */}
              <rect
                x="0"
                y="0"
                width="1024"
                height="1024"
                rx="236"
                fill="#151A20"
                className="launch-splash__squircle"
              />

              {/* Internal radial halo strictly behind the center core */}
              {!reducedMotion && (
                <circle
                  cx="512"
                  cy="512"
                  r="190"
                  fill="url(#ls-core-halo)"
                  className="launch-splash__core-halo"
                />
              )}

              {/* Canonical four inward chamfered mint chevrons */}
              <g fill="#3DF9CA">
                <path d={CHEVRON_TOP_LEFT} className="launch-splash__chevron-tl" />
                <path d={CHEVRON_TOP_RIGHT} className="launch-splash__chevron-tr" />
                <path d={CHEVRON_BOTTOM_LEFT} className="launch-splash__chevron-bl" />
                <path d={CHEVRON_BOTTOM_RIGHT} className="launch-splash__chevron-br" />
                <rect
                  x="446"
                  y="446"
                  width="132"
                  height="132"
                  rx="30"
                  className="launch-splash__core"
                />
              </g>

              {/* Peak lock highlight overlay (opacity-only flash, zero fill repaint) */}
              {!reducedMotion && (
                <rect
                  x="446"
                  y="446"
                  width="132"
                  height="132"
                  rx="30"
                  fill="#9EFFEA"
                  className="launch-splash__core-flash"
                />
              )}
            </svg>

            {/* Squircle rim trace & sweeping rim glint inside mark-scale so strokes hug scale(0.9→1) pixel-for-pixel */}
            {!reducedMotion && (
              <svg
                aria-hidden="true"
                viewBox="96 96 320 320"
                fill="none"
                className="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
              >
                <path
                  d={SQUIRCLE_RIM_PATH}
                  pathLength={100}
                  stroke="var(--splash-stroke)"
                  strokeWidth="1.5"
                  strokeLinecap="round"
                  className="launch-splash__rim-trace"
                />
                <path
                  d={SQUIRCLE_RIM_PATH}
                  pathLength={100}
                  stroke="#9EFFEA"
                  strokeWidth="2.5"
                  strokeLinecap="round"
                  className="launch-splash__rim-glint"
                />
              </svg>
            )}
          </div>
        </div>

        {/* Brand wordmark kept strictly LTR in all locales (fa / ar / en) */}
        <div
          dir="ltr"
          className="launch-splash__wordmark mt-3 font-sans text-[28px] font-bold leading-none tracking-[-0.03em] sm:mt-4 sm:text-[32px]"
        >
          <span style={{ color: 'var(--splash-word-drop)' }}>Drop</span>
          <span style={{ color: 'var(--splash-word-shrink)' }}>Shrink</span>
        </div>

        {/* Localized subtitle reusing existing i18n key */}
        <p className="launch-splash__tagline mt-2.5 max-w-[300px] text-center text-[13px] leading-relaxed text-zinc-400 sm:max-w-[360px]">
          {t('app.tagline')}
        </p>

        {/* Ultra-minimal GPU scaleX progress hairline */}
        {!reducedMotion && (
          <div
            aria-hidden="true"
            dir="ltr"
            className="launch-splash__progress-track mt-7 h-[2px] w-[120px] overflow-hidden rounded-full"
          >
            <div className="launch-splash__progress-fill h-full w-full origin-left rounded-full" />
          </div>
        )}
      </div>
    </div>
  )
}
