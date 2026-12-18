import {
  cloneElement,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointer,
} from 'react'
import {
  ArrowUpRight,
  Check,
  Circle,
  CornerDownLeft,
  Download,
  Pencil,
  Redo2,
  RectangleHorizontal,
  Grid2X2,
  Trash2,
  Type,
  Undo2,
  X,
} from 'lucide-react'
import { native, type Action, type Edit, type Mark, type Meta, type Tool } from './native'
import {
  clamp,
  contains,
  fit,
  full,
  move,
  position,
  region,
  resize,
  toPixel,
  type Point,
  type Region,
} from './geometry'
import { errorText, mod, t } from './strings'

import { clipped, isMask, previewMasks, type Mask } from './redaction'
import { TextInput, TextTools } from './TextTools'
import { fromMark, hex, textMark, type TextDraft, type TextStyle } from './text'
import { MaskTools, strength } from './MaskTools'
import { anchors, bounds, transform } from './markEditing'
import { extend, movement, type Gesture } from './gesture'
const palette = [0xff5147, 0xf79427, 0xffd343, 0x20bf8a, 0x427bff, 0x1a1d2c, 0xffffff]
const tools = [
  ['box', RectangleHorizontal, t('矩形', 'Rectangle')],
  ['ellipse', Circle, t('椭圆', 'Ellipse')],
  ['arrow', ArrowUpRight, t('箭头', 'Arrow')],
  ['pen', Pencil, t('画笔', 'Pen')],
  ['text', Type, t('文字', 'Text')],
  ['mosaic', Grid2X2, t('马赛克、模糊和实色遮挡', 'Mosaic, blur and solid cover')],
] as const
function shape(m: Mark) {
  const [x, y] = m.points[0],
    [a, b] = m.points[m.points.length - 1]
  const r = region([x, y], [a, b]),
    color = hex(m.color)
  const style = {
    fill: 'none',
    stroke: color,
    strokeWidth: m.weight,
    strokeLinecap: 'round' as const,
  }
  const dim = { x: r.x, y: r.y, width: r.w, height: r.h }
  switch (m.tool) {
    case 'text':
      return (
        <image
          {...dim}
          href={'data:image/png;base64,' + m.text!.raster}
          preserveAspectRatio="none"
        />
      )
    case 'box':
      return <rect {...style} {...dim} />
    case 'cover':
    case 'mosaic':
    case 'blur':
      return <rect fill="transparent" {...dim} />
    case 'ellipse':
      return <ellipse {...style} cx={r.x + r.w / 2} cy={r.y + r.h / 2} rx={r.w / 2} ry={r.h / 2} />
    case 'pen': {
      const gaps = new Set(m.breaks)
      const d = m.points.map(([x, y], i) => (!i || gaps.has(i) ? 'M' : 'L') + x + ' ' + y).join(' ')
      return <path {...style} strokeLinejoin="round" d={d} />
    }
    case 'arrow': {
      const theta = Math.atan2(b - y, a - x),
        length = Math.min(m.weight * 4.5, Math.hypot(b - y, a - x) * 0.65)
      const tip = (d: number) =>
        'M' +
        a +
        ' ' +
        b +
        'L' +
        (a - length * Math.cos(theta + d)) +
        ' ' +
        (b - length * Math.sin(theta + d))
      return <path {...style} d={'M' + x + ' ' + y + 'L' + a + ' ' + b + tip(-0.48) + tip(0.48)} />
    }
  }
}

function MarkControls({ mark, scale, index }: { mark: Mark; scale: number; index: number }) {
  const box = bounds(mark)
  return (
    <g className="object-controls" data-mark={index}>
      {mark.tool !== 'arrow' && (
        <rect
          x={box.x}
          y={box.y}
          width={box.w}
          height={box.h}
          fill="none"
          stroke="white"
          strokeWidth={scale}
          strokeDasharray={4 * scale + ' ' + 3 * scale}
        />
      )}
      {anchors(mark, box).map(([key, [x, y]]) => (
        <circle
          key={key}
          data-anchor={key}
          cx={x}
          cy={y}
          r={4 * scale}
          strokeWidth={1.5 * scale}
          style={{ cursor: mark.tool === 'arrow' ? 'crosshair' : key + '-resize' }}
        />
      ))}
    </g>
  )
}

function Magnifier({
  cursor,
  point,
  base,
}: {
  cursor: Point
  point: Point
  base: HTMLCanvasElement
}) {
  const lens = useRef<HTMLCanvasElement>(null)
  const [x, y] = point,
    [a, b] = cursor
  const [color, setColor] = useState('')
  useEffect(() => {
    const ctx = lens.current!.getContext('2d')!
    ctx.imageSmoothingEnabled = false
    ctx.fillStyle = '#222'
    ctx.fillRect(0, 0, 120, 120)
    ctx.drawImage(base, x - 7, y - 7, 15, 15, 0, 0, 120, 120)
    const [red, g, blue] = ctx.getImageData(60, 60, 1, 1).data
    setColor(hex((red << 16) + (g << 8) + blue).toUpperCase())
  }, [base, x, y])
  return (
    <div
      className="lens"
      style={{
        left: a + 164 < innerWidth ? a + 18 : a - 156,
        top: b + 198 < innerHeight ? b + 18 : b - 193,
      }}
    >
      <canvas ref={lens} width="120" height="120" />
      <div className="mesh" />
      <div>
        <span style={{ background: color }} />
        {color}
      </div>
      <div>
        X {x}　Y {y}
      </div>
    </div>
  )
}

export function Editor({ id }: { id: number }) {
  const [meta, setMeta] = useState<Meta>()
  const [data, setData] = useState<Edit>({ region: null, marks: [], revision: 0, redo: false })
  const [size, setSize] = useState([innerWidth, innerHeight])
  const [cursor, setCursor] = useState<Point>()
  const [hover, setHover] = useState<Region>()
  const [draft, setDraft] = useState<Region>()
  const active = useRef<Gesture | undefined>(undefined)
  const [drag, setDrag] = useState<Gesture>()
  const [tool, setTool] = useState<Tool>()
  const [maskKind, setMaskKind] = useState<Mask>('mosaic')
  const [levels, setLevels] = useState({ mosaic: 1, blur: 1 })
  const [coverColor, setCoverColor] = useState(palette[5])
  const [focus, setFocus] = useState<number>()
  const current = focus === undefined ? undefined : data.marks[focus]
  const [writing, setWriting] = useState<TextDraft>()
  const [textStyle, setTextStyle] = useState<TextStyle>({
    size: 20,
    bold: false,
    color: palette[0],
    background: null,
  })
  const input = useRef<HTMLTextAreaElement>(null)
  const composing = useRef(false)
  const mode = writing ? 'text' : (current?.tool ?? tool)
  const [weight, setWeight] = useState(3)
  const [color, setColor] = useState(palette[0])
  const [glow, setGlow] = useState(true)
  const [error, setError] = useState('')
  const canvas = useRef<HTMLCanvasElement>(null)
  const source = useRef<ImageData | null>(null)
  const locked = useRef(false)
  const [width, height] = size
  const view = meta
    ? fit(meta, width, height, meta.source === 'screen')
    : { x: 0, y: 0, w: 1, h: 1 }
  const sx = (meta?.width ?? 1) / view.w,
    sy = (meta?.height ?? 1) / view.h
  const selectedText =
    current?.text && focus !== undefined ? fromMark(current, focus, sx) : undefined
  const selected = draft ?? data.region ?? hover
  const rect = selected
    ? {
        x: view.x + selected.x / sx,
        y: view.y + selected.y / sy,
        w: selected.w / sx,
        h: selected.h / sy,
      }
    : undefined
  const bar = rect ? position(rect, width, height, !!mode) : null
  const style = { left: view.x, top: view.y, width: view.w, height: view.h }
  const project = (x: number, y: number) => toPixel([x, y], view, meta!)
  const hideTools = !!drag || !data.region
  const close = () => {
    if (!locked.current) void native.cancel(id)
  }
  useEffect(() => {
    async function ready() {
      const details = await native.meta(id)
      const raw = await native.pixels(id)
      const base = canvas.current!
      base.width = details.width
      base.height = details.height
      source.current = new ImageData(new Uint8ClampedArray(raw), base.width, base.height)
      base.getContext('2d')!.putImageData(source.current, 0, 0)
      setMeta(details)
      setGlow(details.glow)
      await native.reveal(id)
    }
    const measure = () => setSize([innerWidth, innerHeight])
    window.addEventListener('resize', measure)
    ready().catch(() => native.loadFailed(id))
    return () => window.removeEventListener('resize', measure)
  }, [id])

  const pendingMask = isMask(drag?.mark?.tool) ? drag?.mark : undefined
  const pendingIndex = pendingMask ? drag?.editing?.index : undefined
  const masks = useMemo(() => {
    const marks = data.marks.filter((m) => isMask(m.tool))
    if (!pendingMask) return marks
    if (pendingIndex === undefined) return [...marks, pendingMask]
    return marks.map((m) => (m === data.marks[pendingIndex] ? pendingMask : m))
  }, [data.marks, pendingMask, pendingIndex])
  const draggingMasks = !!(pendingMask || draft)
  useLayoutEffect(() => {
    if (!source.current || !canvas.current || !selected || !masks.length) return
    return previewMasks(
      canvas.current.getContext('2d')!,
      source.current,
      selected,
      masks,
      draggingMasks,
    )
  }, [masks, selected, draggingMasks])

  // The hit order matches the exported image: filters, solid covers, then annotations.
  const layers = useMemo(() => {
    const rank = (m: Mark) => (m.tool === 'cover' ? 1 : isMask(m.tool) ? 0 : 2)
    return data.marks
      .map((mark, index) => ({ mark, index }))
      .sort((a, b) => rank(a.mark) - rank(b.mark))
  }, [data.marks])
  function maskWeight(kind: Mask) {
    return kind === 'cover' ? 2 : strength(kind, levels[kind], sx)
  }
  function chooseMask(kind: Mask, level?: number) {
    if (current && focus !== undefined && isMask(current.tool)) {
      if (current.tool === kind && level === undefined) return
      const mark = {
        ...current,
        tool: kind,
        weight: level === undefined ? maskWeight(kind) : strength(kind, level, sx),
      }
      void apply({ op: 'replace', value: { index: focus, mark } })
    } else {
      if (level !== undefined && kind !== 'cover') setLevels({ ...levels, [kind]: level })
      setTool(kind)
      setMaskKind(kind)
    }
  }

  async function apply(action: Action) {
    if (locked.current) return
    locked.current = true
    setError('')
    try {
      const next = await native.edit(id, data.revision, action)
      setData(next)
      if (action.op !== 'replace') setFocus(undefined)
      if (!next.region) {
        setTool(undefined)
        setHover(undefined)
      }
      return next
    } catch (e) {
      if (e !== 'empty')
        setError(
          e === 'invalid' ? t('无法应用这次编辑。', 'Cannot apply this edit.') : errorText(e),
        )
    } finally {
      setDraft(undefined)
      setDrag(undefined)
      locked.current = false
    }
  }
  function discardText() {
    composing.current = false
    setWriting(undefined)
    setFocus(undefined)
    setError('')
  }
  async function saveText(d: TextDraft) {
    if (!data.region || locked.current || composing.current) return
    if (!d.value.trim()) {
      if (d.index === undefined) return data
      return apply({ op: 'delete', value: d.index })
    }
    // Confirming unchanged text must not reflow a mark partly outside a new crop.
    if (
      d.index !== undefined &&
      selectedText &&
      d.value === selectedText.value &&
      d.size === selectedText.size &&
      d.color === selectedText.color &&
      d.bold === selectedText.bold &&
      d.background === selectedText.background
    )
      return data
    const mark = textMark(d, data.region, sx)
    if (!mark) {
      setError(
        t(
          '文字放不下，请减小字号或缩短内容。',
          'Text does not fit. Reduce the font size or shorten the text.',
        ),
      )
      input.current?.focus()
      return
    }
    return apply(
      d.index === undefined
        ? { op: 'draw', value: mark }
        : { op: 'replace', value: { index: d.index, mark } },
    )
  }
  async function finishText() {
    if (!writing) return data
    const next = await saveText(writing)
    if (next) discardText()
    return next
  }
  function styleText(patch: Partial<TextStyle>) {
    if (writing) {
      setWriting({ ...writing, ...patch })
      if (writing.index === undefined) setTextStyle({ ...textStyle, ...patch })
      setError('')
      input.current?.focus()
    } else if (selectedText) {
      void saveText({ ...selectedText, ...patch })
    } else setTextStyle({ ...textStyle, ...patch })
  }
  function changeStyle(style: { color: number } | { weight: number }) {
    if (current && focus !== undefined) {
      const patch =
        'weight' in style ? { weight: Math.max(1, Math.round(style.weight * sx)) } : style
      void apply({ op: 'replace', value: { index: focus, mark: { ...current, ...patch } } })
    } else if ('weight' in style) setWeight(style.weight)
    else if (tool === 'cover') setCoverColor(style.color)
    else setColor(style.color)
  }
  async function output(save: boolean) {
    if (!data.region || active.current || locked.current) return
    const next = writing ? await finishText() : data
    if (!next) return
    locked.current = true
    setError('')
    try {
      await native.export(id, next.revision, save)
    } catch (e) {
      if (e !== 'dismissed') setError(errorText(e))
    } finally {
      locked.current = false
    }
  }
  function candidates(p: Point) {
    return [...meta!.windows.filter((r) => contains(r, p)), full(meta!)]
  }
  function start(e: ReactPointer<HTMLDivElement>) {
    if (e.button !== 0 || !meta || locked.current || active.current) return
    if (writing) {
      e.preventDefault()
      void finishText()
      return
    }
    const p = project(e.clientX, e.clientY)
    const target = e.target as HTMLElement | SVGElement
    const side = target.dataset.side ?? ''
    const hit = target.closest('[data-mark]')?.getAttribute('data-mark')
    const editing =
      hit != null && !(e.altKey && tool)
        ? { index: Number(hit), anchor: target.dataset.anchor ?? '' }
        : undefined
    const origin = data.region
    if (!side && !contains(view, [e.clientX, e.clientY])) return
    if (origin && !side && !contains(origin, p)) return
    setFocus(editing?.index)
    if (tool === 'text' && origin && !side && !editing) {
      e.preventDefault()
      setError('')
      setWriting({ ...textStyle, at: p, value: '' })
      return
    }
    const mark =
      tool && origin && !side && !editing
        ? {
            tool,
            color: isMask(tool) ? coverColor : color,
            weight: isMask(tool) ? maskWeight(tool) : Math.max(1, Math.round(weight * sx)),
            points: [p, p],
          }
        : undefined
    e.preventDefault()
    try {
      e.currentTarget.setPointerCapture(e.pointerId)
    } catch {
      /* Window listeners still own this gesture. */
    }
    const g = { pointer: e.pointerId, start: p, last: p, origin, side, mark, editing }
    active.current = g
    setDrag(g)
    setCursor([e.clientX, e.clientY])
    setError('')
  }

  function hoverAt(e: ReactPointer<HTMLDivElement>) {
    if (!meta || active.current || data.region || locked.current) return
    const here = contains(view, [e.clientX, e.clientY])
    setCursor(here ? [e.clientX, e.clientY] : undefined)
    setHover(here ? candidates(project(e.clientX, e.clientY))[0] : undefined)
  }

  function abortDrag() {
    active.current = undefined
    setDrag(undefined)
    setDraft(undefined)
  }

  function update(e: PointerEvent) {
    const g = active.current
    if (!g || !meta || locked.current) return
    const step = movement(g, e.pointerId, e.buttons, e.type === 'pointerup')
    if (step === 'ignore') return
    const done = step !== 'continue'
    // Detach before awaiting IPC. A late move or lost capture cannot revive the stroke.
    if (done) active.current = undefined
    const p = step === 'finishLast' ? g.last : project(e.clientX, e.clientY)
    const {
      start: [x, y],
      origin,
      side,
      mark,
    } = g
    const next = { ...g, last: p }
    if (g.editing && origin) {
      const { index, anchor } = g.editing
      const original = data.marks[index]
      const value = transform(original, origin, anchor, p[0] - x, p[1] - y)
      if (done) {
        if (value === original) abortDrag()
        else void apply({ op: 'replace', value: { index, mark: value } })
      } else {
        next.mark = value
        active.current = next
        setDrag(next)
      }
      return
    }
    if (mark && origin) {
      const m = extend(mark, origin, g.last, p)
      if (done) {
        const [a, b] = m.points[m.points.length - 1]
        if (
          (x === a && y === b && m.tool !== 'pen') ||
          (!['pen', 'arrow'].includes(m.tool) && (x === a || y === b))
        )
          abortDrag()
        else void apply({ op: 'draw', value: m })
      } else {
        next.mark = m
        active.current = next
        setDrag(next)
      }
      return
    }
    if (!done) active.current = next
    setCursor([e.clientX, e.clientY])
    let box = origin
      ? side
        ? resize(origin, side, p)
        : move(origin, p[0] - x, p[1] - y, meta)
      : region(g.start, p)
    if (!box.w || !box.h) {
      if (!done) return
      if (!box.w && !box.h && step !== 'finishLast') box = hover ?? candidates(p)[0]
      else {
        abortDrag()
        return
      }
    }
    setDraft(box)
    if (done) void apply({ op: 'select', value: box })
  }

  const updateRef = useRef(update)
  useLayoutEffect(() => {
    updateRef.current = update
  })
  useEffect(() => {
    const pointer = (e: PointerEvent) => updateRef.current(e)
    const cancel = (e: PointerEvent) => {
      if (active.current?.pointer === e.pointerId) abortDrag()
    }
    const blur = () => {
      if (active.current) abortDrag()
    }
    const hidden = () => {
      if (document.hidden) blur()
    }
    window.addEventListener('pointermove', pointer, true)
    window.addEventListener('pointerup', pointer, true)
    window.addEventListener('pointercancel', cancel, true)
    window.addEventListener('lostpointercapture', cancel, true)
    window.addEventListener('blur', blur)
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pointermove', pointer, true)
      window.removeEventListener('pointerup', pointer, true)
      window.removeEventListener('pointercancel', cancel, true)
      window.removeEventListener('lostpointercapture', cancel, true)
      window.removeEventListener('blur', blur)
      document.removeEventListener('visibilitychange', hidden)
    }
  }, [])
  useLayoutEffect(() => {
    function keys(e: KeyboardEvent) {
      if (e.isComposing || e.keyCode === 229 || composing.current || !meta) return
      const k = e.key.toLowerCase(),
        cmd = e.ctrlKey || e.metaKey
      if (writing) {
        if (k === 'escape') {
          e.preventDefault()
          discardText()
        } else if (cmd && k === 'enter') {
          e.preventDefault()
          void finishText()
        } else if (cmd && k === 's') e.preventDefault()
        return
      }
      if (e.target instanceof HTMLSelectElement && k !== 'escape') return
      if (k === 'escape') {
        e.preventDefault()
        close()
        return
      }
      if (drag || locked.current) return
      if (k === 'enter' || (cmd && ['c', 's'].includes(k))) {
        e.preventDefault()
        if (!e.repeat) void output(k === 's')
        return
      }
      if (k === 'g' && !cmd) setGlow(!glow)
      if (cmd && k === 'a') {
        e.preventDefault()
        void apply({ op: 'select', value: full(meta) })
        return
      }
      if (cmd && k === 'z') {
        e.preventDefault()
        void apply({ op: e.shiftKey ? 'redo' : 'undo' })
        return
      }
      if (focus !== undefined && (k === 'delete' || k === 'backspace')) {
        e.preventDefault()
        void apply({ op: 'delete', value: focus })
        return
      }
      if (data.region && k.startsWith('arrow')) {
        e.preventDefault()
        const d = e.shiftKey ? 10 : 1
        const dx = d * (Number(k === 'arrowright') - Number(k === 'arrowleft'))
        const dy = d * (Number(k === 'arrowdown') - Number(k === 'arrowup'))
        if (current && focus !== undefined) {
          void apply({
            op: 'replace',
            value: { index: focus, mark: transform(current, data.region, '', dx, dy) },
          })
        } else void apply({ op: 'select', value: move(data.region, dx, dy, meta) })
      }
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  })
  const point = cursor && meta ? project(...cursor) : undefined
  // At a crop edge the lens could otherwise reveal the portion of a mask outside the crop.
  const lensTouchesMask =
    point &&
    drag?.side &&
    masks.some((m) =>
      clipped(m, {
        x: point[0] - 8,
        y: point[1] - 8,
        w: 16,
        h: 16,
      }),
    )
  return (
    <div
      className="editor"
      onContextMenu={(e) => {
        e.preventDefault()
        if (writing) {
          if (!composing.current) discardText()
        } else if (focus !== undefined || active.current?.editing) {
          abortDrag()
          setFocus(undefined)
        } else if (tool) {
          abortDrag()
          setTool(undefined)
        } else close()
      }}
    >
      <div
        className="stage"
        onPointerDown={start}
        onPointerMove={hoverAt}
        onDragStart={(e) => e.preventDefault()}
        onDoubleClick={(e) => {
          if (writing || locked.current) return
          const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-kind=text]')
          if (hit && !e.altKey) {
            const index = Number(hit.getAttribute('data-mark'))
            const mark = data.marks[index]
            if (mark?.text) {
              setFocus(index)
              setError('')
              setWriting(fromMark(mark, index, sx))
            }
            return
          }
          if (
            !tool &&
            focus === undefined &&
            data.region &&
            !(e.target as Element).closest('[data-mark], [data-side]') &&
            contains(data.region, project(e.clientX, e.clientY))
          )
            void output(false)
        }}
        onWheel={(e) => {
          if (data.region || !hover || drag || !meta) return
          const options = candidates(project(e.clientX, e.clientY))
          const index = options.findIndex(
            (q) => q.x === hover.x && q.y === hover.y && q.w === hover.w && q.h === hover.h,
          )
          setHover(options[clamp(index + Math.sign(e.deltaY), 0, options.length - 1)])
        }}
      >
        <canvas ref={canvas} className="pixels" style={style} />
        {meta && (
          <svg
            className="marks"
            style={style}
            viewBox={'0 0 ' + meta.width + ' ' + meta.height}
            preserveAspectRatio="none"
          >
            {selected && (
              <clipPath id="crop">
                <rect x={selected.x} y={selected.y} width={selected.w} height={selected.h} />
              </clipPath>
            )}
            <g clipPath="url(#crop)">
              {data.region && !mode && (
                <rect
                  className="crop-hit"
                  x={data.region.x}
                  y={data.region.y}
                  width={data.region.w}
                  height={data.region.h}
                />
              )}
              {layers.map(({ mark: m, index: i }) => {
                if (writing?.index === i) return null
                const value = drag?.editing?.index === i && drag.mark ? drag.mark : m
                const visible = shape(value)
                return (
                  <g key={i} data-mark={i} className="object" data-kind={m.tool}>
                    {visible}
                    {m.tool !== 'text' &&
                      !isMask(m.tool) &&
                      cloneElement(visible, {
                        className: 'hit-area',
                        strokeWidth: value.weight + 8 * sx,
                      })}
                  </g>
                )
              })}
              {drag?.mark && !drag.editing && shape(drag.mark)}
              {!writing && current && focus !== undefined && (
                <MarkControls
                  mark={drag?.editing && drag.mark ? drag.mark : current}
                  index={focus}
                  scale={sx}
                />
              )}
            </g>
          </svg>
        )}
        {!rect && <div className="shade" />}
        {rect && selected && (
          <div
            className={
              'spot ' +
              (glow ? 'glow' : 'plain') +
              (mode || (!data.region && !drag) ? ' quiet' : '')
            }
            style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
          >
            <div className="light" />
            <span
              className="tag"
              style={{ top: rect.y < 34 ? 6 : -34, left: clamp(rect.x, 4, width - 178) - rect.x }}
            >
              {selected.w} × {selected.h}　@{+sx.toFixed(2)}x
            </span>
            {!hideTools &&
              !current &&
              !writing &&
              ['nw', 'ne', 'sw', 'se', 'n', 's', 'e', 'w'].map((side) => (
                <i
                  key={side}
                  data-side={side}
                  className={'grip ' + side + (rect.w < 42 || rect.h < 42 ? ' tiny' : '')}
                  style={{ cursor: side + '-resize' }}
                />
              ))}
          </div>
        )}
      </div>
      {meta &&
        point &&
        cursor &&
        canvas.current &&
        !lensTouchesMask &&
        (!data.region || drag?.side) && (
          <Magnifier
            cursor={cursor}
            point={[Math.min(point[0], meta.width - 1), Math.min(point[1], meta.height - 1)]}
            base={canvas.current}
          />
        )}
      {meta && !data.region && !drag && (
        <div className="hint">
          {meta.source === 'screen'
            ? t('单击选窗 · 拖动框选', 'Click a window · Drag to select')
            : t('练习模式 · 拖动框选', 'Practice · Drag to select')}
          　 {mod}+A {t('全选', 'All')}　 Esc {t('退出', 'Exit')}
        </div>
      )}
      {writing && data.region && (
        <div
          onCompositionStart={() => {
            composing.current = true
          }}
          onCompositionEnd={() => {
            composing.current = false
          }}
        >
          <TextInput
            input={input}
            draft={writing}
            crop={data.region}
            view={view}
            scale={sx}
            scaleY={sy}
            change={(value) => {
              setWriting({ ...writing, value })
              setError('')
            }}
          />
        </div>
      )}
      {!hideTools && bar && (
        <div className="toolbar" style={{ left: bar.left, top: bar.top }}>
          {tools.map(([kind, Icon, title]) => (
            <button
              key={kind}
              data-tool={kind}
              title={title}
              aria-label={title}
              aria-pressed={kind === 'mosaic' ? isMask(mode) : mode === kind}
              onClick={async () => {
                if (writing && !(await finishText())) return
                setFocus(undefined)
                const next = kind === 'mosaic' ? maskKind : kind
                setTool(!current && tool === next ? undefined : next)
              }}
            >
              <Icon />
            </button>
          ))}
          <b />
          <button
            disabled={!!writing}
            title={t('撤销', 'Undo')}
            onClick={() => apply({ op: 'undo' })}
          >
            <Undo2 />
          </button>
          <button
            disabled={!!writing || !data.redo}
            title={t('重做', 'Redo')}
            onClick={() => apply({ op: 'redo' })}
          >
            <Redo2 />
          </button>
          <b />
          <button title={t('保存 PNG', 'Save PNG')} onClick={() => output(true)}>
            <Download />
          </button>
          <button title={t('取消', 'Cancel')} onClick={close}>
            <X />
          </button>
          <button
            className="complete"
            title={t('复制并完成', 'Copy and finish')}
            onClick={() => output(false)}
          >
            <Check />
          </button>
          {mode && (
            <div
              className={'properties' + (mode === 'text' ? ' text-properties' : '')}
              style={{ top: bar.panelTop }}
              onMouseDown={(e) => {
                if (writing && !(e.target instanceof HTMLSelectElement)) e.preventDefault()
              }}
            >
              {mode === 'text' ? (
                <TextTools
                  style={writing ?? selectedText ?? textStyle}
                  palette={palette}
                  change={styleText}
                />
              ) : isMask(mode) ? (
                <MaskTools
                  kind={mode}
                  scale={sx}
                  weight={current?.weight ?? maskWeight(mode)}
                  select={chooseMask}
                  adjust={(level) => chooseMask(mode, level)}
                />
              ) : (
                <>
                  {[2, 3, 6].map((n) => (
                    <button
                      key={n}
                      title={n + ' px'}
                      aria-pressed={current ? current.weight === Math.round(n * sx) : weight === n}
                      onClick={() => changeStyle({ weight: n })}
                    >
                      <i style={{ width: n * 1.9, height: n * 1.9 }} />
                    </button>
                  ))}
                  <b />
                </>
              )}
              {mode !== 'text' &&
                mode !== 'mosaic' &&
                mode !== 'blur' &&
                palette.map((n) => (
                  <button
                    key={n}
                    title={hex(n)}
                    aria-pressed={n === (current?.color ?? (mode === 'cover' ? coverColor : color))}
                    onClick={() => changeStyle({ color: n })}
                  >
                    <i style={{ background: hex(n) }} />
                  </button>
                ))}
              {writing && (
                <>
                  <b />
                  <button
                    className="apply-text"
                    aria-label={t('确认文字', 'Apply text')}
                    title={t('确认文字', 'Apply text') + ' · ' + mod + '+Enter'}
                    onClick={() => void finishText()}
                  >
                    <CornerDownLeft />
                  </button>
                </>
              )}
              {!writing && focus !== undefined && (
                <>
                  <b />
                  <button
                    className="remove-mark"
                    title={t('删除标注 · Delete', 'Delete annotation · Delete')}
                    aria-label={t('删除标注', 'Delete annotation')}
                    onClick={() => apply({ op: 'delete', value: focus })}
                  >
                    <Trash2 />
                  </button>
                </>
              )}
            </div>
          )}
        </div>
      )}
      {error && (
        <div role="alert" className="hint">
          {error}
        </div>
      )}
    </div>
  )
}
