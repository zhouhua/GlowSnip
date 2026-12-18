import { expect, it } from 'vitest'
import { anchors, bounds, transform } from '../src/markEditing'
import type { Mark } from '../src/native'

const crop = { x: 10, y: 20, w: 100, h: 80 }
const box: Mark = {
  tool: 'cover',
  weight: 4,
  color: 0,
  points: [
    [70, 60],
    [30, 40],
  ],
}

it('moves a reversed object to the boundary without squeezing it', () => {
  expect(transform(box, crop, '', -100, 100).points).toEqual([
    [50, 100],
    [10, 80],
  ])
  expect(transform(box, crop, '', 5, 8).points).toEqual([
    [75, 68],
    [35, 48],
  ])
})
it('keeps the opposite corner fixed and prevents collapsed redactions', () => {
  expect(transform(box, crop, 'nw', 80, 20).points).toEqual([
    [70, 60],
    [69, 59],
  ])
  expect(transform(box, crop, 'se', 80, 60).points).toEqual([
    [110, 100],
    [30, 40],
  ])
})
it('does not snap partially cropped marks back on click or on axis-aligned movement', () => {
  const narrow = { ...crop, x: 50, w: 60 }
  expect(transform(box, narrow, '', 0, 0)).toBe(box)
  expect(transform(box, narrow, '', 0, 5).points).toEqual([
    [70, 65],
    [30, 45],
  ])
})
it('resizes a split stroke by all its extrema, preserving breaks and source points', () => {
  const pen: Mark = {
    ...box,
    tool: 'pen',
    points: [
      [30, 50],
      [50, 80],
      [10, 20],
      [20, 30],
    ],
    breaks: [2],
  }
  expect(bounds(pen)).toEqual({ x: 10, y: 20, w: 40, h: 60 })
  expect(transform(pen, crop, 'se', 40, -30)).toEqual({
    ...pen,
    points: [
      [50, 35],
      [90, 50],
      [10, 20],
      [30, 25],
    ],
    breaks: [2],
  })
  expect(pen.points[0]).toEqual([30, 50])
})
it('allows an arrow to flip direction, but not collapse', () => {
  const arrow: Mark = { ...box, tool: 'arrow' }
  expect(transform(arrow, crop, 'start', -200, -200).points).toEqual([
    [10, 20],
    [30, 40],
  ])
  expect(transform(arrow, crop, 'end', 40, 20)).toBe(arrow)
})
it('keeps single-axis strokes finite and dots movable', () => {
  const line: Mark = {
    ...box,
    tool: 'pen',
    points: [
      [12, 50],
      [90, 50],
    ],
  }
  expect(anchors(line, bounds(line))).toEqual([
    ['w', [12, 50]],
    ['e', [90, 50]],
  ])
  expect(transform(line, crop, 'w', 3, 15).points).toEqual([
    [15, 50],
    [90, 50],
  ])
  const dot: Mark = {
    ...line,
    points: [
      [12, 50],
      [12, 50],
    ],
  }
  expect(anchors(dot, bounds(dot))).toEqual([])
  expect(transform(dot, crop, '', 3, 15).points).toEqual([
    [15, 65],
    [15, 65],
  ])
})
