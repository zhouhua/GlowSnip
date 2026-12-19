import { clamp, type Point, type Region } from './geometry'
import type { Mark, Tool } from './native'

export const isSegment = (tool: Tool) => tool === 'line' || tool === 'arrow'
export const isStroke = (tool: Tool) => tool === 'pen' || tool === 'highlighter'
export const isNumber = (tool: Tool) => tool === 'number' || tool === 'squareNumber'

export function group(tool: Tool) {
  if (isSegment(tool)) return 'arrow'
  if (isStroke(tool)) return 'pen'
  if (isNumber(tool)) return 'number'
  return tool
}

export type DrawingStyle = Pick<Mark, 'color' | 'weight'> & { fill: number | null }
export const isClosed = (tool: Tool) => tool === 'box' || tool === 'ellipse'
export function choices(tool: Tool) {
  if (isNumber(tool)) return [20, 28, 36]
  if (tool === 'highlight') return [20, 35, 55]
  if (tool === 'loupe') return [2, 3, 4]
  if (tool === 'highlighter') return [10, 16, 24]
  return [2, 3, 6]
}

export function defaultStyle(tool: Tool): DrawingStyle {
  return {
    color:
      tool === 'highlighter' || tool === 'highlight'
        ? 0xffd343
        : tool === 'loupe'
          ? 0x1a1d2c
          : 0xff5147,
    weight: choices(tool)[1],
    fill: null,
  }
}

// Highlight weight is a percentage and loupe weight is a magnification.
// Line widths and badge diameters scale with the display.
export function physical(tool: Tool, value: number, scale: number) {
  if (tool === 'highlight' || tool === 'loupe') return value
  const max = isNumber(tool) ? 256 : tool === 'highlighter' ? 128 : 96
  return clamp(Math.round(value * scale), 1, max)
}

export function placeNumber(mark: Mark, [cx, cy]: Point, crop: Region): Mark {
  const size = Math.min(crop.w, crop.h, mark.weight)
  const x = clamp(Math.round(cx - size / 2), crop.x, crop.x + crop.w - size)
  const y = clamp(Math.round(cy - size / 2), crop.y, crop.y + crop.h - size)
  return {
    ...mark,
    weight: size,
    points: [
      [x, y],
      [x + size, y + size],
    ],
  }
}

export function resizeNumber(mark: Mark, size: number, crop: Region) {
  const [[x, y], [a, b]] = mark.points
  return placeNumber({ ...mark, weight: size }, [(x + a) / 2, (y + b) / 2], crop)
}

export function numberedLayers(marks: Mark[]) {
  let count = 0
  const layers = marks.map((mark, index) => ({
    mark,
    index,
    number: isNumber(mark.tool) ? ++count : 0,
  }))
  return { layers, next: count + 1 }
}
