// @vitest-environment jsdom
import React from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'

import { I18nProvider } from '../i18n'
import ar from '../i18n/ar.json'
import en from '../i18n/en.json'
import fa from '../i18n/fa.json'
import { LaunchSplash } from './LaunchSplash'

const CANONICAL_CHEVRONS = [
  'M144.0 226.0 Q144.0 162.0 208.0 162.0 L372.4 162.0 Q396.0 162.0 412.9 178.5 L464.5 228.9 Q482.0 246.0 482.0 270.4 L482.0 356.2 Q482.0 416.0 440.7 372.7 L359.7 288.0 Q352.0 280.0 340.9 280.0 L292.0 280.0 Q266.0 280.0 266.0 306.0 L266.0 344.8 Q266.0 356.0 274.2 363.7 L360.0 444.5 Q404.0 486.0 343.5 486.0 L249.5 486.0 Q228.0 486.0 211.7 472.0 L164.3 431.4 Q144.0 414.0 144.0 387.3 Z',
  'M880.0 226.0 Q880.0 162.0 816.0 162.0 L651.6 162.0 Q628.0 162.0 611.1 178.5 L559.5 228.9 Q542.0 246.0 542.0 270.4 L542.0 356.2 Q542.0 416.0 583.3 372.7 L664.3 288.0 Q672.0 280.0 683.1 280.0 L732.0 280.0 Q758.0 280.0 758.0 306.0 L758.0 344.8 Q758.0 356.0 749.8 363.7 L664.0 444.5 Q620.0 486.0 680.5 486.0 L774.5 486.0 Q796.0 486.0 812.3 472.0 L859.7 431.4 Q880.0 414.0 880.0 387.3 Z',
  'M144.0 798.0 Q144.0 862.0 208.0 862.0 L372.4 862.0 Q396.0 862.0 412.9 845.5 L464.5 795.1 Q482.0 778.0 482.0 753.6 L482.0 667.8 Q482.0 608.0 440.7 651.3 L359.7 736.0 Q352.0 744.0 340.9 744.0 L292.0 744.0 Q266.0 744.0 266.0 718.0 L266.0 679.2 Q266.0 668.0 274.2 660.3 L360.0 579.5 Q404.0 538.0 343.5 538.0 L249.5 538.0 Q228.0 538.0 211.7 552.0 L164.3 592.6 Q144.0 610.0 144.0 636.7 Z',
  'M880.0 798.0 Q880.0 862.0 816.0 862.0 L651.6 862.0 Q628.0 862.0 611.1 845.5 L559.5 795.1 Q542.0 778.0 542.0 753.6 L542.0 667.8 Q542.0 608.0 583.3 651.3 L664.3 736.0 Q672.0 744.0 683.1 744.0 L732.0 744.0 Q758.0 744.0 758.0 718.0 L758.0 679.2 Q758.0 668.0 749.8 660.3 L664.0 579.5 Q620.0 538.0 680.5 538.0 L774.5 538.0 Q796.0 538.0 812.3 552.0 L859.7 592.6 Q880.0 610.0 880.0 636.7 Z',
]

function mockMatchMedia(reducedMotion: boolean) {
  Object.defineProperty(window, 'matchMedia', {
    writable: true,
    configurable: true,
    value: vi.fn((query: string) => ({
      matches: query.includes('prefers-reduced-motion') ? reducedMotion : false,
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    })),
  })
}

function renderSplash(onComplete?: () => void) {
  return render(
    <I18nProvider>
      <LaunchSplash onComplete={onComplete} />
    </I18nProvider>,
  )
}

describe('LaunchSplash', () => {
  const originalMatchMedia = window.matchMedia

  beforeEach(() => {
    vi.useFakeTimers()
    localStorage.setItem('dropshrink.lang', 'en')
    document.documentElement.dataset.theme = 'dark'
    mockMatchMedia(false)
  })

  afterEach(() => {
    cleanup()
    vi.useRealTimers()
    vi.restoreAllMocks()
    localStorage.removeItem('dropshrink.lang')
    delete document.documentElement.dataset.theme
    Object.defineProperty(window, 'matchMedia', {
      writable: true,
      configurable: true,
      value: originalMatchMedia,
    })
  })

  it('renders canonical DropShrink mark geometry and LTR wordmark', () => {
    renderSplash()

    const splash = screen.getByTestId('launch-splash')
    expect(splash.getAttribute('role')).toBe('dialog')
    expect(splash.getAttribute('aria-modal')).toBe('true')
    expect(splash.getAttribute('aria-label')).toBe('DropShrink')
    expect(splash.getAttribute('data-reduced-motion')).toBeNull()

    const markSvg = splash.querySelector('svg[viewBox="0 0 1024 1024"]')
    expect(markSvg).not.toBeNull()

    const squircle = markSvg?.querySelector('rect.launch-splash__squircle')
    expect(squircle?.getAttribute('x')).toBe('0')
    expect(squircle?.getAttribute('y')).toBe('0')
    expect(squircle?.getAttribute('width')).toBe('1024')
    expect(squircle?.getAttribute('height')).toBe('1024')
    expect(squircle?.getAttribute('rx')).toBe('236')
    expect(squircle?.getAttribute('fill')).toBe('#151A20')

    const chevronGroup = markSvg?.querySelector('g[fill="#3DF9CA"]')
    expect(chevronGroup).not.toBeNull()
    const paths = Array.from(chevronGroup?.querySelectorAll('path') ?? []).map((el) =>
      el.getAttribute('d'),
    )
    expect(paths).toEqual(CANONICAL_CHEVRONS)

    const core = chevronGroup?.querySelector('rect.launch-splash__core')
    expect(core?.getAttribute('x')).toBe('446')
    expect(core?.getAttribute('y')).toBe('446')
    expect(core?.getAttribute('width')).toBe('132')
    expect(core?.getAttribute('height')).toBe('132')
    expect(core?.getAttribute('rx')).toBe('30')

    const wordmark = splash.querySelector('.launch-splash__wordmark')
    expect(wordmark?.getAttribute('dir')).toBe('ltr')
    expect(wordmark?.textContent).toBe('DropShrink')

    expect(splash.textContent).toContain(en['app.tagline'])
    expect(splash.className).not.toContain('backdrop-blur')
  })

  it('plays once, enters exiting phase at 1700ms, calls onComplete and unmounts at 2080ms', () => {
    const onComplete = vi.fn()
    renderSplash(onComplete)

    const splash = screen.getByTestId('launch-splash')
    expect(splash.classList.contains('launch-splash--exiting')).toBe(false)

    act(() => {
      vi.advanceTimersByTime(1699)
    })
    expect(onComplete).not.toHaveBeenCalled()
    expect(screen.getByTestId('launch-splash').classList.contains('launch-splash--exiting')).toBe(
      false,
    )

    act(() => {
      vi.advanceTimersByTime(1)
    })
    expect(onComplete).not.toHaveBeenCalled()
    expect(screen.getByTestId('launch-splash').classList.contains('launch-splash--exiting')).toBe(
      true,
    )

    act(() => {
      vi.advanceTimersByTime(379)
    })
    expect(onComplete).not.toHaveBeenCalled()
    expect(screen.queryByTestId('launch-splash')).not.toBeNull()

    act(() => {
      vi.advanceTimersByTime(1)
    })
    expect(onComplete).toHaveBeenCalledTimes(1)
    expect(screen.queryByTestId('launch-splash')).toBeNull()

    act(() => {
      vi.advanceTimersByTime(5000)
    })
    expect(onComplete).toHaveBeenCalledTimes(1)
  })

  it('skips smoothly on click/tap and calls onComplete only once', () => {
    const onComplete = vi.fn()
    renderSplash(onComplete)

    const splash = screen.getByTestId('launch-splash')
    fireEvent.click(splash)
    fireEvent.click(splash)

    expect(splash.classList.contains('launch-splash--skipping')).toBe(true)
    expect(onComplete).not.toHaveBeenCalled()

    act(() => {
      vi.advanceTimersByTime(219)
    })
    expect(onComplete).not.toHaveBeenCalled()

    act(() => {
      vi.advanceTimersByTime(1)
    })
    expect(onComplete).toHaveBeenCalledTimes(1)
    expect(screen.queryByTestId('launch-splash')).toBeNull()

    act(() => {
      vi.advanceTimersByTime(3000)
    })
    expect(onComplete).toHaveBeenCalledTimes(1)
  })

  it.each(['Escape', 'Enter', ' '])(
    'skips smoothly on "%s" keydown and never double-fires',
    (key) => {
      const onComplete = vi.fn()
      renderSplash(onComplete)

      const firstEvent = new KeyboardEvent('keydown', { key, cancelable: true, bubbles: true })
      const stopPropagationSpy = vi.spyOn(firstEvent, 'stopPropagation')

      act(() => {
        window.dispatchEvent(firstEvent)
      })

      expect(firstEvent.defaultPrevented).toBe(true)
      expect(stopPropagationSpy).toHaveBeenCalled()
      expect(screen.getByTestId('launch-splash').classList.contains('launch-splash--skipping')).toBe(
        true,
      )

      // Repeated skip attempts via keyboard or click must be ignored
      act(() => {
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }))
      })
      fireEvent.click(screen.getByTestId('launch-splash'))

      act(() => {
        vi.advanceTimersByTime(220)
      })
      expect(onComplete).toHaveBeenCalledTimes(1)
      expect(screen.queryByTestId('launch-splash')).toBeNull()

      act(() => {
        vi.advanceTimersByTime(3000)
      })
      expect(onComplete).toHaveBeenCalledTimes(1)
    },
  )

  it('ignores non-skip keys during playback', () => {
    const onComplete = vi.fn()
    renderSplash(onComplete)

    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', cancelable: true }))
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', cancelable: true }))
    })

    expect(screen.getByTestId('launch-splash').classList.contains('launch-splash--skipping')).toBe(
      false,
    )

    act(() => {
      vi.advanceTimersByTime(1000)
    })
    expect(onComplete).not.toHaveBeenCalled()
    expect(screen.queryByTestId('launch-splash')).not.toBeNull()
  })

  it('respects prefers-reduced-motion: reduce with short 400ms dismissal path', () => {
    mockMatchMedia(true)
    const onComplete = vi.fn()
    renderSplash(onComplete)

    const splash = screen.getByTestId('launch-splash')
    expect(splash.getAttribute('data-reduced-motion')).toBe('true')
    expect(splash.classList.contains('launch-splash--reduced')).toBe(true)

    // Decorative motion layers omitted under reduced motion
    expect(splash.querySelector('svg[viewBox="0 0 512 512"]')).toBeNull()
    expect(splash.querySelector('svg[viewBox="96 96 320 320"]')).toBeNull()
    expect(splash.querySelector('.launch-splash__progress-track')).toBeNull()
    expect(splash.querySelector('.launch-splash__core-halo')).toBeNull()
    expect(splash.querySelector('.launch-splash__core-flash')).toBeNull()

    // Canonical mark remains intact
    expect(splash.querySelectorAll('svg[viewBox="0 0 1024 1024"] g[fill="#3DF9CA"] path')).toHaveLength(4)

    act(() => {
      vi.advanceTimersByTime(220)
    })
    expect(splash.classList.contains('launch-splash--exiting')).toBe(true)
    expect(onComplete).not.toHaveBeenCalled()

    act(() => {
      vi.advanceTimersByTime(180)
    })
    expect(onComplete).toHaveBeenCalledTimes(1)
    expect(screen.queryByTestId('launch-splash')).toBeNull()
  })

  it('allows skipping during reduced-motion hold with 180ms exit', () => {
    mockMatchMedia(true)
    const onComplete = vi.fn()
    renderSplash(onComplete)

    fireEvent.click(screen.getByTestId('launch-splash'))
    expect(screen.getByTestId('launch-splash').classList.contains('launch-splash--skipping')).toBe(
      true,
    )

    act(() => {
      vi.advanceTimersByTime(179)
    })
    expect(onComplete).not.toHaveBeenCalled()

    act(() => {
      vi.advanceTimersByTime(1)
    })
    expect(onComplete).toHaveBeenCalledTimes(1)
    expect(screen.queryByTestId('launch-splash')).toBeNull()
  })

  it('cleans up timers and keydown listener on unmount with no leaked callbacks', () => {
    const removeSpy = vi.spyOn(window, 'removeEventListener')
    const onComplete = vi.fn()
    const { unmount } = renderSplash(onComplete)

    unmount()

    expect(removeSpy).toHaveBeenCalledWith('keydown', expect.any(Function), { capture: true })

    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }))
      vi.advanceTimersByTime(5000)
    })
    expect(onComplete).not.toHaveBeenCalled()
  })

  it('survives React StrictMode double-mount and invokes onComplete once', () => {
    const onComplete = vi.fn()
    render(
      <React.StrictMode>
        <I18nProvider>
          <LaunchSplash onComplete={onComplete} />
        </I18nProvider>
      </React.StrictMode>,
    )

    act(() => {
      vi.advanceTimersByTime(2080)
    })
    expect(onComplete).toHaveBeenCalledTimes(1)
    expect(screen.queryByTestId('launch-splash')).toBeNull()
  })

  it('does not reset timer when parent re-renders with a new onComplete reference', () => {
    const firstCallback = vi.fn()
    const latestCallback = vi.fn()

    const { rerender } = render(
      <I18nProvider>
        <LaunchSplash onComplete={firstCallback} />
      </I18nProvider>,
    )

    act(() => {
      vi.advanceTimersByTime(1500)
    })

    rerender(
      <I18nProvider>
        <LaunchSplash onComplete={latestCallback} />
      </I18nProvider>,
    )

    act(() => {
      vi.advanceTimersByTime(580)
    })

    expect(firstCallback).not.toHaveBeenCalled()
    expect(latestCallback).toHaveBeenCalledTimes(1)
    expect(screen.queryByTestId('launch-splash')).toBeNull()
  })

  it('handles dark and light themes cleanly without errors', () => {
    document.documentElement.dataset.theme = 'light'
    const { unmount } = renderSplash()
    expect(screen.getByTestId('launch-splash')).toBeTruthy()
    unmount()

    document.documentElement.dataset.theme = 'dark'
    renderSplash()
    expect(screen.getByTestId('launch-splash')).toBeTruthy()
  })

  it.each([
    { lang: 'fa', dir: 'rtl', tagline: fa['app.tagline'] },
    { lang: 'ar', dir: 'rtl', tagline: ar['app.tagline'] },
    { lang: 'en', dir: 'ltr', tagline: en['app.tagline'] },
  ])(
    'renders cleanly in $lang ($dir) while keeping wordmark strictly LTR',
    ({ lang, dir, tagline }) => {
      localStorage.setItem('dropshrink.lang', lang)
      renderSplash()

      expect(document.documentElement.lang).toBe(lang)
      expect(document.documentElement.dir).toBe(dir)

      const splash = screen.getByTestId('launch-splash')
      const wordmark = splash.querySelector('.launch-splash__wordmark')
      expect(wordmark?.getAttribute('dir')).toBe('ltr')
      expect(wordmark?.textContent).toBe('DropShrink')
      expect(splash.textContent).toContain(tagline)

      const progressTrack = splash.querySelector('.launch-splash__progress-track')
      expect(progressTrack?.getAttribute('dir')).toBe('ltr')
    },
  )

  it('falls back gracefully when window.matchMedia is undefined', () => {
    Object.defineProperty(window, 'matchMedia', {
      writable: true,
      configurable: true,
      value: undefined,
    })

    const onComplete = vi.fn()
    renderSplash(onComplete)

    const splash = screen.getByTestId('launch-splash')
    expect(splash.getAttribute('data-reduced-motion')).toBeNull()

    act(() => {
      vi.advanceTimersByTime(2080)
    })
    expect(onComplete).toHaveBeenCalledTimes(1)
  })
})
