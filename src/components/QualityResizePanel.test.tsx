// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'

import { I18nProvider } from '../i18n'
import { useAppStore } from '../store/useAppStore'
import { QualityResizePanel } from './QualityResizePanel'
import type { AppSettings } from '../types'

vi.mock('../lib/tauri', () => ({
  api: {
    updateSettings: vi.fn().mockResolvedValue(undefined),
    setUiLang: vi.fn().mockResolvedValue(undefined),
  },
}))

import { api } from '../lib/tauri'

const BASE_SETTINGS: AppSettings = {
  maxConcurrent: 2,
  webCodec: 'h264',
  audioCodec: 'auto',
  autoSave: true,
  outputDir: null,
  stripMetadata: true,
  hwAccel: true,
  ffmpegDir: null,
  theme: 'dark',
  qualityMode: 'quality',
  quality: 70,
  targetSizeMb: null,
  resizeWidth: null,
  resizeHeight: null,
  keepAspect: true,
}

describe('QualityResizePanel — slider persistence throttling', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    useAppStore.setState({
      lang: 'en',
      settings: BASE_SETTINGS,
      toasts: [],
    })
  })

  afterEach(() => {
    cleanup()
  })

  it('does not write settings on every slider drag change, and commits once on release', () => {
    render(
      <I18nProvider>
        <QualityResizePanel />
      </I18nProvider>,
    )

    const slider = screen.getByRole('slider')
    fireEvent.change(slider, { target: { value: '60' } })
    fireEvent.change(slider, { target: { value: '50' } })
    fireEvent.change(slider, { target: { value: '45' } })

    expect(api.updateSettings).not.toHaveBeenCalled()

    fireEvent.pointerUp(slider)
    expect(api.updateSettings).toHaveBeenCalledTimes(1)
    expect(api.updateSettings).toHaveBeenCalledWith(
      expect.objectContaining({ quality: 45 }),
    )
  })
})
