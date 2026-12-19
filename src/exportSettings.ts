export type Format = 'png' | 'jpeg' | 'webp' | 'pdf'
export type Percent = 0 | 100 | 125 | 150 | 175 | 200
export type Quality = 60 | 80 | 90
export type Output = {
  format: Format
  scale: Percent
  width: number
  height: number
  quality: Quality
  pixelScale: number
}
export type SavePrefs = {
  format: Format
  scale: Percent
  quality: Quality
  lock: boolean
  copyScale: Percent
}

const formats: Format[] = ['png', 'jpeg', 'webp', 'pdf']
const percents: Percent[] = [0, 100, 125, 150, 175, 200]
const qualities: Quality[] = [60, 80, 90]
export const defaults: SavePrefs = {
  format: 'png',
  scale: 0,
  quality: 90,
  lock: true,
  copyScale: 0,
}

function oneOf<T extends string | number>(value: unknown, options: readonly T[], fallback: T) {
  return options.find((item) => item === value) ?? fallback
}

export function readPrefs(): SavePrefs {
  try {
    const parsed = JSON.parse(localStorage.getItem('output-prefs') || '')
    return {
      format: oneOf(parsed.format, formats, defaults.format),
      scale: oneOf(parsed.scale, percents, defaults.scale),
      quality: oneOf(parsed.quality, qualities, defaults.quality),
      lock: parsed.lock !== false,
      copyScale: oneOf(parsed.copyScale, percents, defaults.copyScale),
    }
  } catch {
    return defaults
  }
}

export function writePrefs(prefs: SavePrefs) {
  localStorage.setItem('output-prefs', JSON.stringify(prefs))
}

// Same rule as the native encoder: percentages describe logical size and never enlarge.
export function targetSize(width: number, height: number, scale: Percent, pixelScale: number) {
  if (!scale) return [width, height]
  const factor = Math.min(1, scale / 100 / Math.max(1, pixelScale))
  return [Math.max(1, Math.round(width * factor)), Math.max(1, Math.round(height * factor))]
}

export function fileSize(bytes: number) {
  if (bytes < 1000) return bytes + ' B'
  if (bytes < 10_000) return (bytes / 1000).toFixed(1) + ' KB'
  if (bytes < 1_000_000) return Math.round(bytes / 1000) + ' KB'
  return (bytes / 1_000_000).toFixed(1) + ' MB'
}
