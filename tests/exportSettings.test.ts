import { expect, it } from 'vitest'
import { targetSize } from '../src/exportSettings'

it('maps logical percentages without enlarging the captured pixels', () => {
  expect(targetSize(1600, 1200, 150, 2)).toEqual([1200, 900])
  expect(targetSize(1600, 1200, 200, 2)).toEqual([1600, 1200])
  expect(targetSize(800, 600, 150, 1)).toEqual([800, 600])
  expect(targetSize(8, 8, 0, 2)).toEqual([8, 8])
})
