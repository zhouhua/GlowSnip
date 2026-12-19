import { useEffect, useRef } from 'react'
import { formulas } from './ocrFormula'
import { findTokens, mergeBreaks, mergeLines, toMarkdown } from './ocrText'
import { tableGrid, toCsv } from './ocrTable'
import type { OcrLine } from './native'
import { t } from './strings'

type Code = { kind: string; text: string }
type Props = {
  text: string
  line: number | null
  word?: string | null
  busy: boolean
  lines?: OcrLine[]
  codes?: Code[]
  change: (text: string) => void
  copy: (text: string) => void
  saveTable?: (rows: string[][]) => void
  saveText?: (text: string, markdown: boolean) => void
  close: () => void
}
export function OcrSheet({
  text,
  line,
  word,
  busy,
  lines,
  codes,
  change,
  copy,
  saveTable,
  saveText,
  close,
}: Props) {
  const table = lines ? tableGrid(lines) : null
  const area = useRef<HTMLTextAreaElement>(null)
  const textRef = useRef(text)
  textRef.current = text
  const tokens = findTokens(text)
  const latex = formulas(text)
  useEffect(() => {
    const node = area.current
    if (line == null || !node) return
    const parts = textRef.current.split('\n')
    const start = parts.slice(0, line).reduce((n, part) => n + part.length + 1, 0)
    const lineText = parts[line] ?? ''
    const offset = word ? Math.max(0, lineText.indexOf(word)) : 0
    const end = word ? start + offset + word.length : start + lineText.length
    node.focus()
    node.setSelectionRange(start + offset, end)
  }, [line, word])
  return (
    <section
      className="ocr-sheet"
      role="dialog"
      aria-label={t('识别文字', 'Recognized text')}
      onKeyDown={(e) => {
        e.stopPropagation()
        if (e.key === 'Escape') {
          e.preventDefault()
          close()
        }
      }}
      onPointerDown={(e) => e.stopPropagation()}
    >
      <header>
        <h2>{t('识别文字', 'Recognized text')}</h2>
        <button onClick={close}>{t('关闭', 'Close')}</button>
      </header>
      <p>
        {t(
          '只识别当前选区里已经遮挡后的画面，文字留在本机。',
          'Only the redacted selection is read, and the text stays on this device.',
        )}
      </p>
      <textarea
        ref={area}
        value={text}
        aria-label={t('识别结果', 'Recognized text')}
        placeholder={busy ? t('正在识别', 'Recognizing') : t('没有识别到文字', 'No text found')}
        onChange={(e) => change(e.target.value)}
      />
      {(tokens.length > 0 || (codes && codes.length > 0)) && (
        <div className="ocr-tokens">
          {codes?.map((code) => (
            <button
              key={code.kind + code.text}
              title={t('复制', 'Copy')}
              onClick={() => copy(code.text)}
            >
              {code.text}
            </button>
          ))}
          {tokens.map((token) => (
            <button
              key={token.kind + token.value}
              title={t('复制', 'Copy')}
              onClick={() => copy(token.value)}
            >
              {token.value}
            </button>
          ))}
        </div>
      )}
      <footer>
        <button disabled={!text.trim()} onClick={() => change(lines?.length ? mergeLines(lines) : mergeBreaks(text))}>
          {t('合并换行', 'Merge lines')}
        </button>
        <button
          disabled={!text.trim() && !(lines && lines.length)}
          onClick={() => copy(lines?.length ? toMarkdown(lines) : text)}
        >
          {t('复制 Markdown', 'Copy Markdown')}
        </button>
        {table && (
          <button onClick={() => copy(toCsv(table))}>{t('复制表格', 'Copy table')}</button>
        )}
        {latex.length > 0 && (
          <button onClick={() => copy(latex.join('\n'))}>{t('复制 LaTeX', 'Copy LaTeX')}</button>
        )}
        {table && saveTable && (
          <button onClick={() => saveTable(table)}>{t('保存 Excel', 'Save Excel')}</button>
        )}
        {saveText && (
          <button
            disabled={!text.trim()}
            onClick={() => saveText(text, false)}
          >
            {t('导出文字', 'Export text')}
          </button>
        )}
        {saveText && (
          <button
            disabled={!text.trim() && !(lines && lines.length)}
            onClick={() => saveText(lines?.length ? toMarkdown(lines) : text, true)}
          >
            {t('导出 Markdown', 'Export Markdown')}
          </button>
        )}
        <button className="primary" disabled={!text.trim()} onClick={() => copy(text)}>
          {t('复制文字', 'Copy text')}
        </button>
      </footer>
    </section>
  )
}
