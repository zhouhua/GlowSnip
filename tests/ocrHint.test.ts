import { expect, it } from 'vitest'
import { hoverItems, looksLikeCode } from '../src/ocrHint'

const line = (text: string, y = 10) => ({ text, x: 8, y, w: 120, h: 16 })

it('offers formula, code and table actions from recognized text', () => {
  expect(looksLikeCode('const n = items.length;')).toBe(true)
  expect(looksLikeCode('https://glow.example/a')).toBe(false)
  const formula = hoverItems(line('E = mc^2'), [line('E = mc^2')], [])
  expect(formula.some((item) => item.value === '$E = mc^2$')).toBe(true)
  const code = hoverItems(line('fn main() {}'), [line('fn main() {}')], [])
  expect(code.some((item) => item.value === 'fn main() {}')).toBe(true)
  const tableLines = [
    { text: 'Name', x: 10, y: 10, w: 40, h: 16 },
    { text: 'Size', x: 80, y: 12, w: 36, h: 16 },
    { text: 'Glow', x: 12, y: 36, w: 40, h: 16 },
    { text: '12', x: 82, y: 38, w: 20, h: 16 },
  ]
  const table = hoverItems(tableLines[0], tableLines, [])
  expect(table.some((item) => item.label === 'CSV' && item.value.includes('Name'))).toBe(true)
})

it('lets a recognized link be opened only as an explicit action', () => {
  const items = hoverItems(line('See https://glow.example/docs'), [line('See https://glow.example/docs')], [])
  expect(items).toEqual(
    expect.arrayContaining([
      { label: 'https://glow.example/docs', value: 'https://glow.example/docs' },
      { label: 'https://glow.example/docs', value: 'https://glow.example/docs', open: true },
    ]),
  )
})

it('lets a recognized path be opened only as an explicit action', () => {
  const items = hoverItems(line('See /Users/demo/shot.png'), [line('See /Users/demo/shot.png')], [])
  expect(items).toEqual(
    expect.arrayContaining([
      { label: '/Users/demo/shot.png', value: '/Users/demo/shot.png' },
      { label: '/Users/demo/shot.png', value: '/Users/demo/shot.png', open: true, path: true },
    ]),
  )
})
