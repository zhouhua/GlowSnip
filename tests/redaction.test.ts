import { it, expect } from 'vitest'
import { blur, mosaic, clipped } from '../src/redaction'
import type { Mark } from '../src/native'
function gray(width: number, samples: number[]): ImageData {
  return {
    width,
    height: samples.length / width,
    data: new Uint8ClampedArray(samples.flatMap((n) => [n, n, n, 255])),
    colorSpace: 'srgb',
  }
}
it('balances uneven mosaic tiles and rounds half up', () => {
  const patch = gray(7, [0, 1, 2, 0, 10, 20, 40])
  mosaic(patch, 3)
  expect(patch.data).toEqual(gray(7, [1, 1, 1, 18, 18, 18, 18]).data)
})
it('blurs horizontal and vertical impulses without padding the boundary', () => {
  for (const width of [1, 7]) {
    const patch = gray(width, [0, 0, 0, 240, 0, 0, 0])
    blur(patch, 2)
    expect(patch.data).toEqual(gray(width, [0, 60, 48, 48, 48, 60, 0]).data)
  }
})
it('uses all four channels correctly for a small mask', () => {
  const patch = gray(2, [0, 0, 0, 0])
  patch.data.set([250, 200, 100, 255])
  blur(patch, 8)
  expect(patch.data).toEqual(new Uint8ClampedArray(Array(4).fill([63, 50, 25, 255]).flat()))
})
it('clips a reversed mask and ignores a region touching only the edge', () => {
  const m: Mark = {
    tool: 'mosaic',
    color: 0,
    points: [
      [20, 12],
      [2, 3],
    ],
    weight: 6,
  }
  expect(clipped(m, { x: 10, y: 4, w: 12, h: 6 })).toEqual({ x: 10, y: 4, w: 10, h: 6 })
  expect(clipped(m, { x: 20, y: 4, w: 12, h: 6 })).toBeNull()
})
