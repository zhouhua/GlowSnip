import { clamp, type Point, type Region } from './geometry'
import type { Mark } from './native'

export type TextStyle = { size: number; color: number; bold: boolean; background: number | null }
export type TextDraft = TextStyle & { value: string; at: Point; index?: number }
export const family = 'system-ui, "PingFang SC", "Microsoft YaHei", sans-serif'
export const hex = (n: number) => '#' + n.toString(16).padStart(6, '0')
export const fontSizes = [12, 14, 16, 18, 20, 24, 28, 32, 36, 40, 48, 56, 64]
const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' })

export function fromMark(mark: Mark, index: number, scale: number): TextDraft {
  const { value, bold, background } = mark.text!
  const size =
    fontSizes.find((n) => Math.round(n * scale) === mark.weight) ?? Math.round(mark.weight / scale)
  return { index, at: mark.points[0], size, color: mark.color, bold, background, value }
}

// Wrap on grapheme boundaries so emoji sequences and combining marks stay together.
export function wrap(value: string, maxWidth: number, measure: (line: string) => number) {
  const lines: string[] = []
  for (const paragraph of value.split('\n')) {
    let line = ''
    for (const { segment } of graphemes.segment(paragraph)) {
      if (line && measure(line + segment) > maxWidth) {
        lines.push(line)
        line = ''
      }
      line += segment
    }
    lines.push(line)
  }
  return lines
}

export function layout(d: TextDraft, crop: Region, scale: number) {
  const size = clamp(Math.round(d.size * scale), 6, 256)
  const font = (d.bold ? '700 ' : '400 ') + size / scale + 'px ' + family
  const pad = Math.max(2, Math.round(size * 0.22))
  const lineHeight = Math.ceil(size * 1.4)
  const ctx = document.createElement('canvas').getContext('2d')!
  ctx.font = font
  const measure = (line: string) => ctx.measureText(line).width * scale
  const limit = Math.min(8192, crop.w)
  const extra = Math.ceil(2 * scale)
  const lines = wrap(d.value, limit - pad * 2 - extra, measure)
  const w = 2 * pad + extra + Math.ceil(Math.max(...lines.map(measure)))
  const h = 2 * pad + lines.length * lineHeight
  const overflow = w > limit || h > Math.min(crop.h, 8192) || w * h > 4194304
  const x = clamp(d.at[0], crop.x, crop.x + crop.w - Math.min(crop.w, w))
  const y = clamp(d.at[1], crop.y, crop.y + crop.h - Math.min(crop.h, h))
  return { font, size, pad, lineHeight, lines, w, h, x, y, overflow }
}

export function textMark(d: TextDraft, crop: Region, scale: number): Mark | null {
  const { font, size, pad, lineHeight, lines, w, h, x, y, overflow } = layout(d, crop, scale)
  if (overflow || d.value.length > 2048) return null
  // This canvas only ever contains the annotation, never the frozen screen or editor UI.
  const layer = document.createElement('canvas')
  layer.width = w
  layer.height = h
  const ctx = layer.getContext('2d')
  if (!ctx) return null
  if (d.background !== null) {
    ctx.fillStyle = hex(d.background)
    ctx.fillRect(0, 0, w, h)
  }
  ctx.scale(scale, scale)
  ctx.font = font
  ctx.fillStyle = hex(d.color)
  const metrics = ctx.measureText('国Ag')
  const ascent = metrics.fontBoundingBoxAscent ?? metrics.actualBoundingBoxAscent
  const descent = metrics.fontBoundingBoxDescent ?? metrics.actualBoundingBoxDescent
  const baseline = Math.round((lineHeight + scale * (ascent - descent)) / 2)
  lines.forEach((line, i) =>
    ctx.fillText(line, pad / scale, (pad + baseline + i * lineHeight) / scale),
  )
  const raster = layer.toDataURL('image/png').split(',')[1]
  if (!raster || raster.length > 2097152) return null
  return {
    tool: 'text',
    color: d.color,
    weight: size,
    points: [
      [x, y],
      [x + w, y + h],
    ],
    text: { value: d.value, bold: d.bold, background: d.background, raster },
  }
}
