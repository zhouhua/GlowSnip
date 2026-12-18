import { isStroke, isNumber, placeNumber } from './drawing'
import { clamp, type Point, type Region } from './geometry'
import type { Mark } from './native'

export type Gesture = {
  pointer: number
  start: Point
  last: Point
  origin: Region | null
  side: string
  mark?: Mark
  editing?: { index: number; anchor: string }
}

function inside([x, y]: Point, r: Region) {
  return x >= r.x && y >= r.y && x <= r.x + r.w && y <= r.y + r.h
}

// Clip from a known interior point to the first crossed edge.
function intersection([x, y]: Point, [a, b]: Point, r: Region): Point {
  const dx = a - x,
    dy = b - y
  const t = Math.min(
    1,
    dx === 0 ? Infinity : ((dx > 0 ? r.x + r.w : r.x) - x) / dx,
    dy === 0 ? Infinity : ((dy > 0 ? r.y + r.h : r.y) - y) / dy,
  )
  return [Math.round(x + t * dx), Math.round(y + t * dy)]
}

export function extend(mark: Mark, r: Region, last: Point, p: Point): Mark {
  if (isNumber(mark.tool)) return placeNumber(mark, p, r)
  if (!isStroke(mark.tool)) {
    const end: Point = [clamp(p[0], r.x, r.x + r.w), clamp(p[1], r.y, r.y + r.h)]
    return { ...mark, points: [mark.points[0], end] }
  }
  if (mark.points.length >= 32766 || (last[0] === p[0] && last[1] === p[1])) return mark
  const was = inside(last, r),
    now = inside(p, r)
  if (!was && !now) return mark
  if (!was)
    return {
      ...mark,
      breaks: [...(mark.breaks ?? []), mark.points.length],
      points: [...mark.points, intersection(p, last, r), p],
    }
  return { ...mark, points: [...mark.points, now ? p : intersection(last, p, r)] }
}

export function movement(g: Gesture, pointer: number, buttons: number, up: boolean) {
  if (g.pointer !== pointer) return 'ignore'
  if (up) return 'commit'
  return (buttons & 1) === 0 ? 'finishLast' : 'continue'
}
