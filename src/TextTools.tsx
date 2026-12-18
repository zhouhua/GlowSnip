import { useState, type RefObject } from 'react'
import { Bold, PaintBucket, Baseline, Ban } from 'lucide-react'
import { family, fontSizes, hex, layout, type TextDraft, type TextStyle } from './text'
import { clamp, type Region } from './geometry'
import { mod, t } from './strings'

type Props = { style: TextStyle; palette: number[]; change: (patch: Partial<TextStyle>) => void }
export function TextTools({ style, palette, change }: Props) {
  const [fill, setFill] = useState(false)
  const title = t('文字颜色', 'Text color'),
    bg = t('背景颜色', 'Background color'),
    bold = t('粗体', 'Bold')
  return (
    <>
      <select
        className="text-size"
        title={t('字号', 'Font size')}
        aria-label={t('字号', 'Font size')}
        value={style.size}
        onChange={(e) => change({ size: Number(e.currentTarget.value) })}
      >
        {fontSizes.map((size) => (
          <option key={size}>{size}</option>
        ))}
      </select>
      <button
        title={bold}
        aria-label={bold}
        data-bold
        aria-pressed={style.bold}
        onClick={() => change({ bold: !style.bold })}
      >
        <Bold />
      </button>
      <b />
      <button
        title={title}
        aria-label={title}
        data-color="ink"
        aria-pressed={!fill}
        onClick={() => setFill(false)}
      >
        <Baseline />
      </button>
      <button
        title={bg}
        aria-label={bg}
        data-color="background"
        aria-pressed={fill}
        onClick={() => setFill(true)}
      >
        <PaintBucket />
      </button>
      {fill && (
        <button
          className="swatch"
          title={t('透明背景', 'Transparent background')}
          aria-label={t('透明背景', 'Transparent background')}
          aria-pressed={style.background === null}
          onClick={() => change({ background: null })}
        >
          <Ban size={15} />
        </button>
      )}
      {palette.map((n) => (
        <button
          key={n}
          className="swatch"
          title={hex(n)}
          aria-label={(fill ? bg : title) + ' ' + hex(n)}
          aria-pressed={n === (fill ? style.background : style.color)}
          onClick={() => change(fill ? { background: n } : { color: n })}
        >
          <i style={{ background: hex(n) }} />
        </button>
      ))}
    </>
  )
}

type InputProps = {
  input: RefObject<HTMLTextAreaElement | null>
  draft: TextDraft
  crop: Region
  view: Region
  scale: number
  scaleY: number
  change: (s: string) => void
}
export function TextInput({ input, draft, crop, view, scale, scaleY, change }: InputProps) {
  const box = layout(draft, crop, scale)
  const minimum = draft.value ? Math.min(crop.x + crop.w - box.x, 98 * scale) : 98 * scale
  const w = Math.min(crop.w, Math.max(box.w, Math.round(minimum)))
  const x = clamp(box.x, crop.x, crop.x + crop.w - w)
  const label = t('输入文字', 'Type text')
  return (
    <textarea
      autoFocus
      ref={input}
      className="text-input"
      spellCheck={false}
      rows={1}
      aria-label={label}
      placeholder={label}
      title={
        t('回车换行，', 'Enter for a new line, ') + mod + t('+回车确认文字', '+Enter to apply')
      }
      value={draft.value}
      maxLength={2048}
      autoCorrect="off"
      autoCapitalize="off"
      onChange={(e) => change(e.currentTarget.value.replaceAll('\t', '    '))}
      aria-invalid={box.overflow}
      style={{
        left: view.x + x / scale,
        top: view.y + box.y / scaleY,
        width: w / scale,
        height: Math.min(box.h, crop.h) / scaleY,
        padding: box.pad / scale,
        fontFamily: family,
        fontSize: box.size / scale,
        fontWeight: draft.bold ? 700 : 400,
        lineHeight: box.lineHeight / scaleY + 'px',
        color: hex(draft.color),
        background: draft.background === null ? 'transparent' : hex(draft.background),
      }}
    />
  )
}
