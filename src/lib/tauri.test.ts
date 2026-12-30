import { describe, expect, it } from 'vitest'

import { ALL_SUPPORTED_EXTENSIONS, AUDIO_EXTENSIONS, fileExtension, isOfficialReleaseUrl } from './tauri'

describe('fileExtension', () => {
  it('extracts and lowercases extensions on both path styles', () => {
    expect(fileExtension('/movies/Clip.MP4')).toBe('mp4')
    expect(fileExtension('C:\\Users\\me\\video.AVI')).toBe('avi')
    expect(fileExtension('/tmp/archive.tar.gz')).toBe('gz')
    expect(fileExtension('photo.jpeg')).toBe('jpeg')
  })

  it('returns an empty string when there is no extension', () => {
    expect(fileExtension('/tmp/no-extension')).toBe('')
    expect(fileExtension('')).toBe('')
  })
})

describe('ALL_SUPPORTED_EXTENSIONS', () => {
  it('contains the video, image and audio sets without duplicates', () => {
    const set = new Set(ALL_SUPPORTED_EXTENSIONS)
    expect(set.size).toBe(ALL_SUPPORTED_EXTENSIONS.length)
    for (const ext of ['mp4', 'mkv', 'webm', 'mov', 'ogv', 'jpg', 'png', 'webp', 'gif', 'ico', ...AUDIO_EXTENSIONS]) {
      expect(set.has(ext), ext).toBe(true)
    }
    expect(set.has('exe')).toBe(false)
  })
})

describe('isOfficialReleaseUrl', () => {
  it('allows only official DropShrink release URLs', () => {
    expect(isOfficialReleaseUrl('https://github.com/SamRonin/dropshrink/releases/tag/v0.8.0')).toBe(true)
    expect(isOfficialReleaseUrl('https://github.com/evil/dropshrink/releases/tag/v0.8.0')).toBe(false)
    expect(isOfficialReleaseUrl('http://github.com/SamRonin/dropshrink/releases/tag/v0.8.0')).toBe(false)
  })
})
