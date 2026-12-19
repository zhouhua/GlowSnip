import { describe, expect, it } from 'vitest'
import { edgeSides, fit, full, lensView, move, position, region, resize, toPixel, zoomLens, type Point } from '../src/geometry'

const image = { width: 1600, height: 1200 }

describe('physical pixel boundaries', () => {
  it.each([
    [1, [200, 160], [600, 360]],
    [1.5, [200, 150], [600, 375]],
    [2, [100, 80], [300, 180]],
  ] as const)('outer edges at %sx with a negative monitor offset', (scale, p, q) => {
    const view = { x: -1600, y: -150, w: image.width / scale, h: image.height / scale }
    const map = ([x, y]: readonly [number, number]) =>
      toPixel([view.x + x, view.y + y], view, image)
    const expected =
      scale === 1.5 ? { x: 300, y: 225, w: 600, h: 338 } : { x: 200, y: 160, w: 400, h: 200 }
    expect(region(map(p), map(q))).toEqual(expected)
    expect(region(map(q), map(p))).toEqual(expected)
  })
  it('preserves the bottom-right pixel and clips drags beyond a screen', () => {
    const view = { x: 10, y: 10, w: 800, h: 600 }
    const pixel = (point: Point) => toPixel(point, view, image)
    expect(region(pixel([809.5, 609.5]), pixel([900, 900]))).toEqual({
      x: 1599,
      y: 1199,
      w: 1,
      h: 1,
    })
    expect(region(pixel([-20, 0]), pixel([810, 610]))).toEqual(full(image))
  })
  it('clamps moves and keeps the opposite edge when resizing', () => {
    const r = { x: 600, y: 200, w: 110, h: 50 }
    expect(move(r, 2000, -800, image)).toEqual({ x: 1490, y: 0, w: 110, h: 50 })
    expect(resize(r, 'nw', [900, 500])).toEqual({ x: 709, y: 249, w: 1, h: 1 })
  })
  it('flips controls at the bottom, reserving room for properties', () => {
    const p = position({ x: 40, y: 700, w: 300, h: 100 }, 1200, 800, true)
    expect(p).toEqual({ top: 648, left: 4, panelTop: -52 })
  })
})

it('keeps the expanded toolbar and both rows visible near the lower right corner', () => {
  const p = position({ x: 660, y: 520, w: 138, h: 55 }, 800, 600, true)
  expect(p).toEqual({ left: 228, top: 468, panelTop: -52 })
})

it('marks selection sides whose outer glow has no room', () => {
  expect(edgeSides({ x: 0, y: 40, w: 120, h: 80 }, { x: 0, y: 0, w: 800, h: 600 })).toEqual({
    n: false,
    s: false,
    w: true,
    e: false,
  })
  expect(edgeSides({ x: 700, y: 540, w: 100, h: 60 }, { x: 0, y: 0, w: 800, h: 600 })).toEqual({
    n: false,
    s: true,
    w: false,
    e: true,
  })
  expect(edgeSides({ x: 40, y: 40, w: 120, h: 80 }, { x: 0, y: 0, w: 800, h: 600 })).toEqual({
    n: false,
    s: false,
    w: false,
    e: false,
  })
})

it('zooms a fitted history view around the pointer', () => {
  const base = fit({ width: 400, height: 200 }, 800, 600, false, true)
  const next = zoomLens(base, 1, 0, 0, base.x + base.w / 2, base.y + base.h / 2, 2)
  expect(next.zoom).toBe(2)
  const view = lensView(base, next.zoom, next.x, next.y)
  expect(view.w).toBe(base.w * 2)
  expect(view.x + view.w / 2).toBeCloseTo(base.x + base.w / 2)
  expect(view.y + view.h / 2).toBeCloseTo(base.y + base.h / 2)
})
