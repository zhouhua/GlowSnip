import type { OcrLine } from './native'

export type TokenKind = 'url' | 'email' | 'phone' | 'path' | 'color'
export type TextToken = { kind: TokenKind; value: string }

const url = /https?:\/\/[^\s<>"']+/gi
const email = /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g
const phone = /(?:\+\d[\d\s().-]{6,}\d|\d[\d\s().-]{6,}\d)/g
const path =
  /(?:file:\/\/[^\s<>"']+|~\/[^\s<>"']+|\/(?:Users|home|tmp|var|opt|usr|etc|Volumes|private)\/[^\s<>"']+|(?<![A-Za-z])[A-Za-z]:[\\/][^\s<>"']+)/g
const color =
  /#(?:[0-9A-Fa-f]{8}|[0-9A-Fa-f]{6}|[0-9A-Fa-f]{3})\b|rgba?\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}(?:\s*,\s*(?:0|1|0?\.\d+))?\s*\)/g

function clean(value: string) {
  return value.replace(/[.,;:!?)]+$/g, '')
}

function digits(value: string) {
  return value.replace(/\D/g, '').length
}

// URLs and mail are taken first so a number inside a link is not listed again.
export function findTokens(text: string): TextToken[] {
  const found: TextToken[] = []
  const seen = new Set<string>()
  const take = (kind: TokenKind, value: string) => {
    const next = kind === 'color' ? value.trim() : clean(value)
    const key = kind + ':' + next
    if (!next || seen.has(key)) return
    seen.add(key)
    found.push({ kind, value: next })
  }
  for (const match of text.matchAll(url)) take('url', match[0])
  for (const match of text.matchAll(email)) take('email', match[0])
  const linked = found.map((token) => token.value)
  for (const match of text.matchAll(path)) {
    if (linked.some((value) => value.includes(clean(match[0])))) continue
    take('path', match[0])
  }
  for (const match of text.matchAll(color)) take('color', match[0])
  const covered = found.map((token) => token.value)
  for (const match of text.matchAll(phone)) {
    if (digits(match[0]) < 7) continue
    if (covered.some((value) => value.includes(clean(match[0])))) continue
    take('phone', match[0])
  }
  return found
}

function cjk(value: string) {
  return /[\u3400-\u9fff]/.test(value)
}

function joinLine(left: string, right: string) {
  if (!left) return right
  if (!right) return left
  if (cjk(left.slice(-1)) || cjk(right[0])) return left + right
  if (/\s$/.test(left) || /^\s/.test(right)) return left + right
  return left + ' ' + right
}

export function mergeBreaks(text: string) {
  return text
    .split(/\n{2,}/)
    .map((block) =>
      block
        .split('\n')
        .map((line) => line.trim())
        .filter(Boolean)
        .reduce(joinLine, ''),
    )
    .filter(Boolean)
    .join('\n\n')
}

export function mergeLines(lines: OcrLine[]) {
  if (!lines.length) return ''
  const ordered = [...lines].sort((a, b) => a.y - b.y || a.x - b.x)
  const heights = ordered.map((line) => line.h).sort((a, b) => a - b)
  const median = heights[Math.floor((heights.length - 1) / 2)] || 1
  const rows: OcrLine[][] = []
  for (const line of ordered) {
    const row = rows[rows.length - 1]
    if (row && Math.abs(line.y - row[0].y) <= median * 0.6) row.push(line)
    else rows.push([line])
  }
  const paragraphs: string[] = []
  let current = ''
  let previous: OcrLine | undefined
  for (const row of rows) {
    row.sort((a, b) => a.x - b.x)
    const text = row.map((line) => line.text.trim()).filter(Boolean).reduce(joinLine, '')
    if (!text) continue
    const head = row[0]
    const wrap =
      previous &&
      Math.abs(head.x - previous.x) <= median * 1.5 &&
      head.y - (previous.y + previous.h) <= median * 0.7 &&
      Math.abs(head.h - previous.h) <= median * 0.45
    current = wrap ? joinLine(current, text) : current ? current + '\n' + text : text
    previous = head
  }
  if (current) paragraphs.push(current)
  return paragraphs.join('\n')
}

export function toMarkdown(lines: OcrLine[]) {
  if (!lines.length) return ''
  const ordered = [...lines].sort((a, b) => a.y - b.y || a.x - b.x)
  const heights = ordered.map((line) => line.h).sort((a, b) => a - b)
  const median = heights[Math.floor((heights.length - 1) / 2)] || 1
  const blocks: string[] = []
  for (const line of ordered) {
    const text = line.text.trim()
    if (!text) continue
    if (/^([-*•]|\d+[.)])\s+/.test(text)) blocks.push(text.replace(/^•\s+/, '- '))
    else if (line.h >= median * 1.35) blocks.push('## ' + text)
    else blocks.push(text)
  }
  return blocks.join('\n\n')
}
