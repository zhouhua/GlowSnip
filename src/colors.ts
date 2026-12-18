import { hex } from './text'
export const formats = ['HEX', 'RGB', 'HSL', 'HSV']
export function colorText(c: number, mode: number) {
  const r = c >> 16,
    g = (c >> 8) & 255,
    b = c & 255
  if (!mode) return hex(c).toUpperCase()
  if (mode === 1) return `rgb(${r}, ${g}, ${b})`
  const v = Math.max(r, g, b),
    d = v - Math.min(r, g, b),
    l = v - d / 2
  const h = !d ? 0 : v === r ? (g - b) / d : v === g ? 2 + (b - r) / d : 4 + (r - g) / d
  const s = !d ? 0 : mode === 2 ? d / 2 / Math.min(l, 255 - l) : d / v
  return `${formats[mode].toLowerCase()}(${Math.round(h * 60 + 360) % 360}, ${Math.round(s * 100)}%, ${Math.round((100 * (mode === 2 ? l : v)) / 255)}%)`
}
