import { Droplets, Grid2X2, Square } from 'lucide-react'
import { t } from './strings'
import type { Mask } from './redaction'

const kinds = [
  ['mosaic', Grid2X2, t('马赛克', 'Mosaic')],
  ['blur', Droplets, t('模糊', 'Blur')],
  [
    'cover',
    Square,
    t('实色遮挡 · 适合敏感信息', 'Solid cover · Recommended for sensitive content'),
  ],
] as const
const levels = [t('弱', 'Low'), t('中', 'Mid'), t('强', 'High')]
export function strength(kind: Mask, level: number, scale: number) {
  const logical = kind === 'blur' ? [4, 8, 14] : [6, 12, 20]
  return Math.min(96, Math.max(2, Math.round(logical[level] * scale)))
}
type Props = {
  kind: Mask
  scale: number
  weight: number
  select: (kind: Mask) => void
  adjust: (level: number) => void
}
export function MaskTools({ kind, scale, weight, select, adjust }: Props) {
  return (
    <>
      {kinds.map(([value, Icon, title]) => (
        <button
          key={value}
          data-mask={value}
          title={title}
          aria-label={title}
          aria-pressed={kind === value}
          onClick={() => select(value)}
        >
          <Icon fill={value === 'cover' ? 'currentColor' : 'none'} />
        </button>
      ))}
      <b />
      {kind !== 'cover' &&
        levels.map((label, i) => (
          <button
            key={i}
            title={label}
            aria-label={label}
            data-level={i}
            aria-pressed={weight === strength(kind, i, scale)}
            onClick={() => adjust(i)}
          >
            <svg viewBox="0 0 20 20" stroke="none" fill="currentColor" aria-hidden="true">
              {[0, 1, 2].map((n) => (
                <rect
                  key={n}
                  x={2 + n * 6}
                  y={12 - n * 4}
                  width="4"
                  height={5 + n * 4}
                  rx="1"
                  opacity={i >= n ? 1 : 0.2}
                />
              ))}
            </svg>
          </button>
        ))}
    </>
  )
}
