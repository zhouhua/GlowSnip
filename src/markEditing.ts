import { isSegment, isNumber } from './drawing'
import { clamp, resize, type Point, type Region } from './geometry'
import type { Mark } from './native'

export function bounds({ points }: Mark): Region {
  let [x, y] = points[0]
  let right = x,
    bottom = y
  for (const [a, b] of points) {
    x = Math.min(x, a)
    y = Math.min(y, b)
    right = Math.max(right, a)
    bottom = Math.max(bottom, b)
  }
  return { x, y, w: right - x, h: bottom - y }
}

export function anchors(mark: Mark, box: Region): [string, Point][] {
  if (mark.tool === 'text' || isNumber(mark.tool)) return []
  if (isSegment(mark.tool))
    return [
      ['start', mark.points[0]],
      ['end', mark.points[1]],
    ]
  const { x, y, w, h } = box
  if (!w && !h) return []
  if (!h)
    return [
      ['w', [x, y]],
      ['e', [x + w, y]],
    ]
  if (!w)
    return [
      ['n', [x, y]],
      ['s', [x, y + h]],
    ]
  return [
    ['nw', [x, y]],
    ['ne', [x + w, y]],
    ['se', [x + w, y + h]],
    ['sw', [x, y + h]],
  ]
}

// Always transform the original points. Incremental rounding distorts long strokes.
// After a crop, leave already clipped pixels in place until moved back into view.
export function transform(mark: Mark, crop: Region, anchor: string, dx: number, dy: number): Mark {
  if (!dx && !dy) return mark
  const box = bounds(mark)
  const left = Math.min(box.x, crop.x),
    top = Math.min(box.y, crop.y)
  const right = Math.max(box.x + box.w, crop.x + crop.w)
  const bottom = Math.max(box.y + box.h, crop.y + crop.h)
  if (!anchor) {
    const stepX = clamp(dx, left - box.x, right - box.x - box.w)
    const stepY = clamp(dy, top - box.y, bottom - box.y - box.h)
    return { ...mark, points: mark.points.map(([x, y]) => [x + stepX, y + stepY]) }
  }
  if (isSegment(mark.tool)) {
    const index = anchor === 'start' ? 0 : 1
    const [x, y] = mark.points[index]
    const end: Point = [clamp(x + dx, left, right), clamp(y + dy, top, bottom)]
    const other = mark.points[1 - index]
    if (end[0] === other[0] && end[1] === other[1]) return mark
    return { ...mark, points: index ? [other, end] : [end, other] }
  }
  const next = resize(box, anchor, [
    clamp(box.x + (anchor.includes('e') ? box.w : 0) + dx, left, right),
    clamp(box.y + (anchor.includes('s') ? box.h : 0) + dy, top, bottom),
  ])
  return {
    ...mark,
    points: mark.points.map(([x, y]) => [
      box.w ? next.x + Math.round(((x - box.x) * next.w) / box.w) : x,
      box.h ? next.y + Math.round(((y - box.y) * next.h) / box.h) : y,
    ]),
  }
}
