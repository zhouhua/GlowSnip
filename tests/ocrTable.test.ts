import { expect, it } from 'vitest'
import { tableGrid, toCsv } from '../src/ocrTable'

it('builds a two-by-two grid from aligned ocr boxes', () => {
  const grid = tableGrid([
    { text: 'Name', x: 10, y: 10, w: 40, h: 16 },
    { text: 'Size', x: 80, y: 12, w: 36, h: 16 },
    { text: 'Glow', x: 12, y: 36, w: 40, h: 16 },
    { text: '12', x: 82, y: 38, w: 20, h: 16 },
  ])
  expect(grid).toEqual([
    ['Name', 'Size'],
    ['Glow', '12'],
  ])
  expect(toCsv(grid!)).toBe('Name,Size\nGlow,12')
})

it('quotes csv cells that contain commas', () => {
  expect(toCsv([['a,b', 'c"d']])).toBe('"a,b","c""d"')
})

it('leaves ordinary paragraphs as plain text', () => {
  expect(
    tableGrid([
      { text: 'Capture the screen', x: 10, y: 10, w: 160, h: 16 },
      { text: 'and copy it', x: 12, y: 32, w: 90, h: 16 },
    ]),
  ).toBeNull()
})
