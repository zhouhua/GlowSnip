import { expect, it } from 'vitest'
import { colorText } from '../src/colors'

it('formats the same pixel across all four modes', () => {
  expect([0, 1, 2, 3].map((mode) => colorText(0xff0080, mode))).toEqual([
    '#FF0080', 'rgb(255, 0, 128)', 'hsl(330, 100%, 50%)', 'hsv(330, 100%, 100%)',
  ])
  expect(colorText(0xffffff, 2)).toBe('hsl(0, 0%, 100%)')
  expect(colorText(0, 3)).toBe('hsv(0, 0%, 0%)')
  expect(colorText(0x008040, 3)).toBe('hsv(150, 100%, 50%)')
})
