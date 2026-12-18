import { expect, it } from 'vitest'
import { renderLoupe } from '../src/loupe'

function frame(width: number, height: number, pixels: [number, number, number[]][]) {
  const data = new Uint8ClampedArray(width * height * 4).fill(255)
  for (const [x, y, color] of pixels) {
    data.set(color, (y * width + x) * 4)
  }
  return data
}

it('magnifies the flattened crop and clamps samples that fall outside it', () => {
  const crop = { x: 0, y: 0, w: 24, h: 24 }
  const lens = { x: 4, y: 4, w: 16, h: 16 }
  const pixels = frame(24, 24, [
    [11, 11, [0, 0, 255, 255]],
    [9, 11, [255, 0, 0, 255]],
  ])
  const out = renderLoupe(pixels, crop, lens, 2, 0xff00ff)
  const at = (x: number, y: number) => Array.from(out.subarray((y * 16 + x) * 4, (y * 16 + x) * 4 + 4))
  expect(at(6, 6)).toEqual([0, 0, 255, 255])
  expect(at(2, 6)).toEqual([255, 0, 0, 255])
  expect(at(0, 6)).toEqual([255, 0, 255, 255])

  const edge = { x: 12, y: 12, w: 12, h: 12 }
  const shifted = frame(12, 12, [[0, 0, [0, 255, 0, 255]]])
  const clamped = renderLoupe(shifted, edge, { x: 0, y: 0, w: 16, h: 16 }, 2, 0x0000ff)
  const origin = (12 * 16 + 12) * 4
  expect(Array.from(clamped.subarray(origin, origin + 4))).toEqual([0, 255, 0, 255])
})
