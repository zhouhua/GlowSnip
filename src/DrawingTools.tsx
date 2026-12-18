import { ArrowUpRight, Slash, Pencil, Highlighter, Circle, Square } from 'lucide-react'
import { choices, group, isNumber, physical } from './drawing'
import type { Tool } from './native'
import { t } from './strings'

function BadgeIcon({ square = false }: { square?: boolean }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {square ? (
        <rect x="2" y="2" width="20" height="20" rx="4" />
      ) : (
        <circle cx="12" cy="12" r="10" />
      )}
      <path d="M10 10l2.5-2V16M10 16h5" />
    </svg>
  )
}
const variants = {
  arrow: [
    ['arrow', ArrowUpRight, t('箭头', 'Arrow')],
    ['line', Slash, t('直线', 'Line')],
  ],
  pen: [
    ['pen', Pencil, t('画笔', 'Pen')],
    ['highlighter', Highlighter, t('荧光笔', 'Highlighter')],
  ],
  number: [
    ['number', Circle, t('圆形序号', 'Round number')],
    ['squareNumber', Square, t('方形序号', 'Square number')],
  ],
} as const

export function GroupIcon({ kind }: { kind: Tool }) {
  if (isNumber(kind)) return <BadgeIcon square={kind === 'squareNumber'} />
  const Icon =
    kind === 'line'
      ? Slash
      : kind === 'arrow'
        ? ArrowUpRight
        : kind === 'highlighter'
          ? Highlighter
          : Pencil
  return <Icon />
}

type Props = {
  mode: Tool
  scale: number
  weight: number
  choose: (tool: Tool) => void
  change: (value: number) => void
}
export function DrawingTools({ mode, scale, weight, choose, change }: Props) {
  const key = group(mode)
  const options = key === 'arrow' || key === 'pen' || key === 'number' ? variants[key] : undefined
  return (
    <>
      {options && (
        <>
          {options.map(([kind, Icon, label]) => (
            <button
              key={kind}
              data-variant={kind}
              aria-label={label}
              title={label}
              aria-pressed={mode === kind}
              onClick={() => choose(kind)}
            >
              <Icon />
            </button>
          ))}
          <b />
        </>
      )}
      {choices(mode).map((value, i) => {
        const opacity = mode === 'highlight'
        const title = opacity ? t('不透明度 ', 'Opacity ') + value + '%' : value + ' px'
        const size = mode === 'highlighter' ? [6, 10, 15][i] : value * 1.9
        return (
          <button
            key={value}
            data-weight={value}
            className={opacity ? 'strength' : ''}
            title={title}
            aria-label={title}
            aria-pressed={weight === physical(mode, value, scale)}
            onClick={() => change(value)}
          >
            {opacity ? (
              value + '%'
            ) : isNumber(mode) ? (
              [t('小', 'S'), t('中', 'M'), t('大', 'L')][i]
            ) : (
              <i style={{ width: size, height: size }} />
            )}
          </button>
        )
      })}
      <b />
    </>
  )
}
