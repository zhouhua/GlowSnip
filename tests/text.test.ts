import { expect, it } from 'vitest'
import { fromMark, wrap } from '../src/text'
import { anchors, bounds, transform } from '../src/markEditing'
import type { Mark } from '../src/native'

it('preserves explicit empty lines and trailing newlines', () => {
  expect(wrap('第一行\n\n第二行\n', 100, (s) => s.length)).toEqual(['第一行', '', '第二行', ''])
})
it('wraps on graphemes without splitting emoji, combining marks or a wide glyph', () => {
  expect(wrap('中👩‍💻e\u0301A', 1, (s) => s.length)).toEqual(['中', '👩‍💻', 'e\u0301', 'A'])
})
it('fits exact line widths and breaks longer strings', () => {
  expect(wrap('AB中文C', 4, (s) => s.length * 2)).toEqual(['AB', '中文', 'C'])
})
it('preserves logical font size and the glyph layer on a fractional monitor', () => {
  const mark: Mark = {
    tool: 'text',
    color: 0,
    weight: 25,
    points: [
      [12, 10],
      [82, 50],
    ],
    text: { value: 'A', raster: 'layer', background: null, bold: true },
  }
  expect(fromMark(mark, 3, 1.25)).toEqual({
    size: 20,
    index: 3,
    at: [12, 10],
    color: 0,
    value: 'A',
    background: null,
    bold: true,
  })
  expect(anchors(mark, bounds(mark))).toEqual([])
  const moved = transform(mark, { x: 0, y: 0, w: 100, h: 100 }, '', 90, 8)
  expect(moved.points).toEqual([
    [30, 18],
    [100, 58],
  ])
  expect(moved.text).toEqual(mark.text)
})
