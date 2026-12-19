import type { OcrLine, ScanCode } from './native'
import { looksLikeFormula, toLatex } from './ocrFormula'
import { tableGrid, toCsv } from './ocrTable'
import { findTokens } from './ocrText'

export type HintItem = { label: string; value: string; open?: boolean; path?: boolean }

export function looksLikeCode(text: string) {
  const value = text.trim()
  if (value.length < 4 || value.length > 200) return false
  if (/https?:\/\//i.test(value) || /@/.test(value)) return false
  return /[{};]|=>|::|\b(function|const|let|var|import|return|class|def|fn|pub)\b/.test(value)
}

export function hoverItems(
  line: OcrLine,
  lines: OcrLine[],
  codes: ScanCode[],
): HintItem[] {
  const items: HintItem[] = []
  const seen = new Set<string>()
  const add = (item: HintItem) => {
    const key = (item.open ? 'open:' : 'copy:') + item.value
    if (!item.value || seen.has(key)) return
    seen.add(key)
    items.push(item)
  }
  for (const token of findTokens(line.text)) {
    add({ label: token.value, value: token.value })
    if (token.kind === 'url') add({ label: token.value, value: token.value, open: true })
    if (token.kind === 'path') add({ label: token.value, value: token.value, open: true, path: true })
  }
  for (const code of codes) {
    if (
      code.x < line.x + line.w &&
      code.x + code.w > line.x &&
      code.y < line.y + line.h &&
      code.y + code.h > line.y
    )
      add({ label: code.text, value: code.text })
  }
  if (looksLikeFormula(line.text)) {
    const latex = toLatex(line.text)
    add({ label: 'LaTeX', value: latex })
  }
  if (looksLikeCode(line.text)) add({ label: line.text, value: line.text })
  const table = tableGrid(lines)
  if (table) add({ label: 'CSV', value: toCsv(table) })
  return items
}
