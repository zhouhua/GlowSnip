import { expect, it } from 'vitest'
import { numberedLayers, physical, placeNumber, resizeNumber } from '../src/drawing'
import { extend } from '../src/gesture'
import { anchors, bounds, transform } from '../src/markEditing'
import type { Mark } from '../src/native'

const crop = { x: 10, y: 20, w: 100, h: 80 }
const badge: Mark = {
  tool: 'number',
  weight: 40,
  color: 0xff5147,
  points: [
    [20, 30],
    [60, 70],
  ],
}

it('centers, clamps and resizes badges without distorting them', () => {
  expect(placeNumber(badge, [109, 98], crop).points).toEqual([
    [70, 60],
    [110, 100],
  ])
  expect(resizeNumber(badge, 20, crop).points).toEqual([
    [30, 40],
    [50, 60],
  ])
  expect(placeNumber(badge, [12, 25], { ...crop, h: 12 })).toEqual({
    ...badge,
    weight: 12,
    points: [
      [10, 20],
      [22, 32],
    ],
  })
  expect(anchors(badge, bounds(badge))).toEqual([])
})
it('keeps both badge shapes in one sequence, including clipped marks', () => {
  const numbered = numberedLayers([
    badge,
    { ...badge, tool: 'box' },
    { ...badge, tool: 'squareNumber' },
  ])
  expect(numbered.layers.map((l) => l.number)).toEqual([1, 0, 2])
  expect(numbered.next).toBe(3)
})
it('moves just one endpoint of an axis-aligned line and allows reversal', () => {
  const line: Mark = {
    ...badge,
    tool: 'line',
    points: [
      [30, 30],
      [30, 70],
    ],
  }
  expect(anchors(line, bounds(line))).toEqual([
    ['start', [30, 30]],
    ['end', [30, 70]],
  ])
  expect(transform(line, crop, 'end', 40, -50).points).toEqual([
    [30, 30],
    [70, 20],
  ])
  expect(transform(line, crop, 'end', 0, -40)).toBe(line)
})
it('splits a highlighter stroke on reentry without changing the first segment', () => {
  const start: Mark = {
    ...badge,
    tool: 'highlighter',
    points: [
      [30, 30],
      [30, 30],
    ],
  }
  const off = extend(start, crop, [30, 30], [140, 30])
  const move = extend(off, crop, [140, 30], [140, 80])
  const result = extend(move, crop, [140, 80], [70, 80])
  expect(result.points).toEqual([
    [30, 30],
    [30, 30],
    [110, 30],
    [110, 80],
    [70, 80],
  ])
  expect(result.breaks).toEqual([3])
})
it('scales brush widths and badge diameters but never opacity', () => {
  expect(physical('highlighter', 16, 1.5)).toBe(24)
  expect(physical('highlight', 35, 2)).toBe(35)
  expect(physical('loupe', 3, 2)).toBe(3)
  expect(physical('squareNumber', 28, 2)).toBe(56)
})
