// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'

vi.mock('@tauri-apps/plugin-opener', () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}))

import { openUrl } from '@tauri-apps/plugin-opener'
import { MarkdownView } from './MarkdownView'

describe('MarkdownView', () => {
  afterEach(() => {
    cleanup()
    vi.clearAllMocks()
  })

  it('renders headings, bold, inline code, lists, and GitHub alerts', () => {
    const md = [
      '## Highlights',
      '> [!TIP]',
      '> **Faster** builds with `ffmpeg`.',
      '- Added **Arabic** README',
      '- Fixed *video* preview',
    ].join('\n')

    render(<MarkdownView source={md} />)
    expect(screen.getByText('Highlights')).toBeTruthy()
    expect(screen.getByText('Faster').tagName).toBe('STRONG')
    expect(screen.getByText('ffmpeg').tagName).toBe('CODE')
    expect(screen.getByText('Arabic').tagName).toBe('STRONG')
    expect(screen.getByText('video').tagName).toBe('EM')
  })

  it('opens safe https links via openUrl and rejects javascript: URLs', () => {
    const md = [
      '[Official](https://github.com/SamRonin/dropshrink)',
      '[Unsafe](javascript:alert(1))',
    ].join('\n')

    render(<MarkdownView source={md} />)
    fireEvent.click(screen.getByRole('button', { name: 'Official' }))
    expect(openUrl).toHaveBeenCalledWith('https://github.com/SamRonin/dropshrink')
    expect(screen.queryByRole('button', { name: 'Unsafe' })).toBeNull()
    expect(screen.getByText(/Unsafe/)).toBeTruthy()
  })

  it('does not interpret raw HTML tags', () => {
    render(<MarkdownView source='<script>alert("xss")</script>' />)
    expect(document.querySelector('script')).toBeNull()
    expect(screen.getByText('<script>alert("xss")</script>')).toBeTruthy()
  })
})
