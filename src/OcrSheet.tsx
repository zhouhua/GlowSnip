import { useEffect, useRef } from 'react'
import { findTokens } from './ocrText'
import { t } from './strings'

type Props = {
  text: string
  line: number | null
  busy: boolean
  change: (text: string) => void
  copy: (text: string) => void
  close: () => void
}
export function OcrSheet({ text, line, busy, change, copy, close }: Props) {
  const area = useRef<HTMLTextAreaElement>(null)
  const textRef = useRef(text)
  textRef.current = text
  const tokens = findTokens(text)
  useEffect(() => {
    const node = area.current
    if (line == null || !node) return
    const parts = textRef.current.split('\n')
    const start = parts.slice(0, line).reduce((n, part) => n + part.length + 1, 0)
    const end = start + (parts[line]?.length ?? 0)
    node.focus()
    node.setSelectionRange(start, end)
  }, [line])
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
      {tokens.length > 0 && (
        <div className="ocr-tokens">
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
        <button className="primary" disabled={!text.trim()} onClick={() => copy(text)}>
          {t('复制文字', 'Copy text')}
        </button>
      </footer>
    </section>
  )
}
