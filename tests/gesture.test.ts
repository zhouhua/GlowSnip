import { describe, it, expect } from 'vitest'
import { extend, movement, type Gesture } from '../src/gesture'
import type { Mark } from '../src/native'
import type { Point } from '../src/geometry'
const box = { x: 10, y: 20, w: 100, h: 80 }
const from: Point = [35, 40]
const gesture: Gesture = { pointer: 8, origin: box, side: '', start: from, last: [90, 45] }
const mark: Mark = { tool: 'pen', color: 0x121212, weight: 3, points: [from, from] }

describe('pointer ownership', () => {
  it('ignores other pointers and stops when the primary button is released', () => {
    expect(movement(gesture, 2, 0, true)).toBe('ignore')
    expect(movement(gesture, 8, 1, false)).toBe('continue')
    expect(movement(gesture, 8, 0, false)).toBe('finishLast')
    expect(movement(gesture, 8, 2, false)).toBe('finishLast')
    expect(movement(gesture, 8, 0, true)).toBe('commit')
  })
  it.each(['box', 'arrow', 'line', 'highlight', 'ellipse', 'cover', 'loupe'] as const)(
    'keeps the anchor across a boundary for %s',
    (tool) => {
      const outside = extend({ ...mark, tool }, box, from, [175, 50])
      expect(outside.points).toEqual([from, [110, 50]])
      const inside = extend(outside, box, [175, 50], [65, 55])
      expect(inside.points).toEqual([from, [65, 55]])
    },
  )
  it('splits the path on reentry without drawing along the edge', () => {
    const exit = extend(mark, box, from, [150, 40])
    const offscreen = extend(exit, box, [150, 40], [150, 75])
    const entry = extend(offscreen, box, [150, 75], [50, 75])
    expect(entry.points).toEqual([from, from, [110, 40], [110, 75], [50, 75]])
    expect(entry.breaks).toEqual([3])
  })
})
