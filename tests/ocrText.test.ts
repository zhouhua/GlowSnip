import { expect, it } from 'vitest'
import { findTokens, mergeBreaks, mergeLines, toMarkdown } from '../src/ocrText'

it('lists links, mail and phone numbers without splitting a url', () => {
  const tokens = findTokens(
    'See https://glow.example/a?id=13800138000. Mail me@glow.dev or +86 138-0013-8000.',
  )
  expect(tokens).toEqual([
    { kind: 'url', value: 'https://glow.example/a?id=13800138000' },
    { kind: 'email', value: 'me@glow.dev' },
    { kind: 'phone', value: '+86 138-0013-8000' },
  ])
})

it('lists local paths and colors without opening them', () => {
  const tokens = findTokens(
    'Save /Users/glow/shot.png and C:\\Temp\\a.png. Tint #3af and rgb(12, 34, 56).',
  )
  expect(tokens).toEqual([
    { kind: 'path', value: '/Users/glow/shot.png' },
    { kind: 'path', value: 'C:\\Temp\\a.png' },
    { kind: 'color', value: '#3af' },
    { kind: 'color', value: 'rgb(12, 34, 56)' },
  ])
})

it('joins wrapped latin lines with a space and keeps paragraph breaks', () => {
  expect(mergeBreaks('Hello\nworld\n\nNext')).toBe('Hello world\n\nNext')
  expect(mergeBreaks('流光\n截图')).toBe('流光截图')
})

it('rebuilds wrapped ocr lines from nearby boxes', () => {
  const text = mergeLines([
    { text: 'Capture', x: 10, y: 10, w: 80, h: 16 },
    { text: 'the screen', x: 12, y: 30, w: 90, h: 16 },
    { text: 'Done', x: 10, y: 70, w: 40, h: 16 },
  ])
  expect(text).toBe('Capture the screen\nDone')
})

it('marks taller lines as markdown headings', () => {
  expect(
    toMarkdown([
      { text: 'Title', x: 0, y: 0, w: 40, h: 28 },
      { text: 'Body', x: 0, y: 40, w: 40, h: 16 },
    ]),
  ).toBe('## Title\n\nBody')
})
