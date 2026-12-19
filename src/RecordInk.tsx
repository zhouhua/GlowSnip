import { useEffect, useRef, useState, type PointerEvent as ReactPointer } from 'react'
import { MarkPreview } from './MarkPreview'
import { clamp, type Point } from './geometry'
import { native, type Mark, type Tool } from './native'
import { t } from './strings'

const tools: { id: Tool | 'laser'; zh: string; en: string }[] = [
  { id: 'pen', zh: '画笔', en: 'Pen' },
  { id: 'arrow', zh: '箭头', en: 'Arrow' },
  { id: 'box', zh: '矩形', en: 'Box' },
  { id: 'laser', zh: '激光笔', en: 'Laser' },
]
const colors = [0xff5147, 0xffd343, 0x3dd68c, 0x4c8dff, 0xffffff]

function pixel(event: ReactPointer, node: HTMLElement, width: number, height: number): Point {
  const box = node.getBoundingClientRect()
  return [
    clamp(Math.round(((event.clientX - box.left) * width) / Math.max(1, box.width)), 0, width),
    clamp(Math.round(((event.clientY - box.top) * height) / Math.max(1, box.height)), 0, height),
  ]
}

export function RecordInk({ width, height }: { width: number; height: number }) {
  const stage = useRef<HTMLDivElement>(null)
  const [tool, setTool] = useState<Tool | 'laser'>('pen')
  const [color, setColor] = useState(0xff5147)
  const [marks, setMarks] = useState<Mark[]>([])
  const [draft, setDraft] = useState<Mark>()
  const [persist, setPersist] = useState(true)
  const drawing = useRef<Mark | undefined>(undefined)
  useEffect(() => {
    document.documentElement.classList.add('ink')
    return () => document.documentElement.classList.remove('ink')
  }, [])
  async function publish(next: Mark[]) {
    setMarks(next)
    await native.recordInk(next).catch(() => {})
  }
  function start(event: ReactPointer<HTMLDivElement>) {
    if (event.button !== 0 || !stage.current) return
    event.currentTarget.setPointerCapture(event.pointerId)
    const point = pixel(event, stage.current, width, height)
    if (tool === 'laser') {
      void native.recordLaser(point[0], point[1]).catch(() => {})
      return
    }
    drawing.current = { tool, color, weight: 3, points: [point, point] }
    setDraft(drawing.current)
  }
  function move(event: ReactPointer<HTMLDivElement>) {
    if (tool === 'laser' && stage.current) {
      const point = pixel(event, stage.current, width, height)
      void native.recordLaser(point[0], point[1]).catch(() => {})
      return
    }
    const current = drawing.current
    if (!current || !stage.current) return
    const point = pixel(event, stage.current, width, height)
    const next =
      current.tool === 'pen'
        ? { ...current, points: [...current.points, point] }
        : { ...current, points: [current.points[0], point] }
    drawing.current = next
    setDraft(next)
  }
  function end() {
    const current = drawing.current
    drawing.current = undefined
    setDraft(undefined)
    if (!current) return
    const [start, last] = [current.points[0], current.points[current.points.length - 1]]
    if (current.tool !== 'pen' && start[0] === last[0] && start[1] === last[1]) return
    const mark =
      current.tool === 'pen' && current.points.length < 2
        ? { ...current, points: [start, start] }
        : current
    if (mark.points.length < 2) return
    void publish([...marks, mark])
  }
  return (
    <div
      className="record-ink"
      ref={stage}
      onPointerDown={start}
      onPointerMove={move}
      onPointerUp={end}
      onPointerCancel={end}
      onContextMenu={(event) => event.preventDefault()}
    >
      <div
        className="record-ink-bar"
        onPointerDown={(event) => event.stopPropagation()}
      >
        {tools.map((item) => (
          <button
            key={item.id}
            type="button"
            aria-pressed={tool === item.id}
            title={t(item.zh, item.en)}
            onClick={() => setTool(item.id)}
          >
            {t(item.zh, item.en)}
          </button>
        ))}
        {colors.map((value) => (
          <button
            key={value}
            type="button"
            className="record-ink-color"
            aria-pressed={color === value}
            title={t('颜色', 'Color')}
            style={{ background: '#' + value.toString(16).padStart(6, '0') }}
            onClick={() => setColor(value)}
          />
        ))}
        <button
          type="button"
          aria-pressed={persist}
          title={t('持久标注', 'Keep marks')}
          onClick={() => {
            const next = !persist
            setPersist(next)
            void native.recordInkPersist(next).catch(() => {})
          }}
        >
          {persist ? t('持久', 'Keep') : t('临时', 'Fade')}
        </button>
        <button type="button" title={t('撤销', 'Undo')} onClick={() => void publish(marks.slice(0, -1))}>
          {t('撤销', 'Undo')}
        </button>
        <button type="button" title={t('清除', 'Clear')} onClick={() => void publish([])}>
          {t('清除', 'Clear')}
        </button>
        <button
          type="button"
          title={t('结束标注', 'Done')}
          onClick={() => void native.recordInkClose().catch(() => {})}
        >
          {t('完成', 'Done')}
        </button>
      </div>
      <svg viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none">
        {[...marks, ...(draft ? [draft] : [])].map((mark, index) => (
          <MarkPreview key={index} mark={mark} number={0} scale={1} />
        ))}
      </svg>
    </div>
  )
}
