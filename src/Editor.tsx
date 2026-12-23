import { colorText } from './colors'
import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointer,
} from 'react'
import {
  Ban,
  Blend,
  Check,
  Circle,
  PaintBucket,
  Square,
  CornerDownLeft,
  Copy,
  Download,
  Redo2,
  RectangleHorizontal,
  Grid2X2,
  Pin,
  Trash2,
  ChevronsDown,
  Languages,
  Sparkles,
  ScanText,
  Video,
  ZoomIn,
  Type,
  Undo2,
  X,
} from 'lucide-react'
import {
  native,
  type Action,
  type Edit,
  type Mark,
  type Meta,
  type OcrLine,
  type ScanCode,
  type ScrollState,
  type Tool,
} from './native'
import {
  clamp,
  contains,
  edgeSides,
  fit,
  full,
  lensView,
  move,
  position,
  region,
  resize,
  toPixel,
  zoomLens,
  type Point,
  type Region,
} from './geometry'
import { errorText, mod, t, zh } from './strings'
import { hoverItems, type HintItem } from './ocrHint'

import { clipped, isMask, previewMasks, type Mask } from './redaction'
import { TextInput, TextTools } from './TextTools'
import { fromMark, hex, textMark, type TextDraft, type TextStyle } from './text'
import { MaskTools, strength } from './MaskTools'
import { transform } from './markEditing'
import { MarkControls, MarkPreview } from './MarkPreview'
import { DrawingTools, GroupIcon } from './DrawingTools'
import {
  defaultStyle,
  group,
  isClosed,
  isNumber,
  isSegment,
  isStroke,
  numberedLayers,
  physical,
  placeNumber,
  resizeNumber,
  type DrawingStyle,
} from './drawing'
import { extend, movement, type Gesture } from './gesture'
import { paintLoupe } from './loupe'
import { readPrefs, type Output } from './exportSettings'
import { SaveSheet } from './SaveSheet'
import { OcrSheet } from './OcrSheet'
import { TranslateSheet } from './TranslateSheet'
import { AiSheet, type AiTurn } from './AiSheet'
import { ScrollSheet } from './ScrollSheet'
const palette = [0xff5147, 0xf79427, 0xffd343, 0x20bf8a, 0x427bff, 0x1a1d2c, 0xffffff]
const tools = [
  ['box', RectangleHorizontal, t('矩形', 'Rectangle')],
  ['ellipse', Circle, t('椭圆', 'Ellipse')],
  ['arrow', null, t('箭头、直线', 'Arrow and line')],
  ['pen', null, t('画笔、荧光笔', 'Pen and highlighter')],
  ['text', Type, t('文字', 'Text')],
  ['number', null, t('序号', 'Number')],
  ['highlight', Blend, t('区域高亮', 'Area highlight')],
  ['loupe', ZoomIn, t('标注放大镜', 'Annotation magnifier')],
  ['mosaic', Grid2X2, t('马赛克、模糊和实色遮挡', 'Mosaic, blur and solid cover')],
] as const
function Magnifier({
  mode,
  cursor,
  point,
  base,
}: {
  mode: number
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
        left: a + 225 < innerWidth ? a + 18 : a - 208,
        width: mode ? 190 : 136,
        top: b + 198 < innerHeight ? b + 18 : b - 193,
      }}
    >
      <canvas ref={lens} width="120" height="120" />
      <div className="mesh" />
      <div>
        <span style={{ background: color }} />
        {color && colorText(parseInt(color.slice(1), 16), mode)}
      </div>
      <div>
        X {x}　Y {y}
      </div>
    </div>
  )
}

type PinEditor = {
  history?: boolean
  image: ImageData
  edit: Edit
  finish: (revision?: number) => Promise<void>
}
type RecordPrefs = {
  format: 'mp4' | 'gif'
  cursor: boolean
  cursorStyle: 'system' | 'ring' | 'arrow'
  countdown: boolean
  seconds: number
  zoom: number
  clicks: boolean
  spotlight: boolean
  trail: boolean
  keys: boolean
  keyPos: 'bottom' | 'top'
  inset: boolean
  preview: boolean
  system: boolean
  mic: boolean
  scale: number
  quality: number
}

function recordPrefs(): RecordPrefs {
  const fallback: RecordPrefs = {
    format: 'mp4',
    cursor: true,
    cursorStyle: 'system',
    countdown: true,
    seconds: 0,
    zoom: 0,
    clicks: false,
    spotlight: false,
    trail: false,
    keys: false,
    keyPos: 'bottom',
    inset: false,
    preview: true,
    system: true,
    mic: false,
    scale: 100,
    quality: 100,
  }
  try {
    const raw = globalThis.localStorage?.getItem('glowsnip.record')
    if (!raw) return fallback
    const parsed = JSON.parse(raw) as Partial<RecordPrefs>
    const format = parsed.format === 'gif' ? 'gif' : 'mp4'
    const seconds = [0, 15, 30, 60, 180, 300, 600].includes(Number(parsed.seconds))
      ? Number(parsed.seconds)
      : 0
    const zoom = [0, 1.5, 2, 3, 4].includes(Number(parsed.zoom)) ? Number(parsed.zoom) : 0
    return {
      format,
      cursor: parsed.cursor !== false,
      cursorStyle:
        parsed.cursorStyle === 'ring' || parsed.cursorStyle === 'arrow'
          ? parsed.cursorStyle
          : 'system',
      countdown: parsed.countdown !== false,
      seconds: format === 'gif' && seconds > 60 ? 60 : seconds,
      zoom,
      clicks: parsed.clicks === true,
      spotlight: parsed.spotlight === true,
      trail: parsed.trail === true,
      keys: parsed.keys === true,
      keyPos: parsed.keyPos === 'top' ? 'top' : 'bottom',
      inset: parsed.inset === true,
      preview: parsed.preview !== false,
      system: parsed.system !== false,
      mic: parsed.mic === true,
      scale: [50, 75, 100].includes(Number(parsed.scale)) ? Number(parsed.scale) : 100,
      quality: [50, 100, 150].includes(Number(parsed.quality)) ? Number(parsed.quality) : 100,
    }
  } catch {
    return fallback
  }
}

export function Editor({ id, pin }: { id: number; pin?: PinEditor }) {
  const [meta, setMeta] = useState<Meta>()
  const [data, setData] = useState<Edit>(
    pin?.edit ?? { region: null, marks: [], revision: 0, redo: false },
  )
  const [size, setSize] = useState([innerWidth, innerHeight])
  const picker = !pin && new URLSearchParams(location.search).get('picker') === 'true'
  const [colorMode, setMode] = useState(0),
    [fine, setFine] = useState<Point>(),
    [picked, setPicked] = useState('')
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
  const [styles, setStyles] = useState<Partial<Record<Tool, DrawingStyle>>>({})
  const [paintFill, setPaintFill] = useState(false)
  const [variants, setVariants] = useState<Partial<Record<Tool, Tool>>>({})
  const styleFor = (kind: Tool) => styles[kind] ?? defaultStyle(kind)
  const activeStyle = mode ? styleFor(mode) : undefined
  const [glow, setGlow] = useState(true)
  const [skslGlow, setSkslGlow] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [sheet, setSheet] = useState(false)
  const [ocr, setOcr] = useState<OcrLine[] | null>(null)
  const [ocrLine, setOcrLine] = useState<number | null>(null)
  const [ocrWord, setOcrWord] = useState<string | null>(null)
  const [recUrl, setRecUrl] = useState('')
  const [ocrText, setOcrText] = useState('')
  const [ocrBusy, setOcrBusy] = useState(false)
  const [preview, setPreview] = useState<OcrLine[] | null>(null)
  const [codes, setCodes] = useState<ScanCode[]>([])
  const [hint, setHint] = useState<{ x: number; y: number; items: HintItem[] }>()
  const hintTimer = useRef(0)
  const previewRev = useRef(-1)
  const [translateOpen, setTranslateOpen] = useState(false)
  const [translateUrl, setTranslateUrl] = useState('')
  const [translateFrom, setTranslateFrom] = useState('auto')
  const [translateTo, setTranslateTo] = useState('zh')
  const [translateKey, setTranslateKey] = useState('')
  const [translateKeySet, setTranslateKeySet] = useState(false)
  const [translateProfiles, setTranslateProfiles] = useState<
    { id: string; name: string; url: string; has_key: boolean }[]
  >([])
  const [translateActive, setTranslateActive] = useState('')
  const [translateSource, setTranslateSource] = useState('')
  const [translateOut, setTranslateOut] = useState('')
  const [translateRev, setTranslateRev] = useState(-1)
  const [translateBusy, setTranslateBusy] = useState(false)
  const [translateConfirm, setTranslateConfirm] = useState(false)
  const [officialOrigin, setOfficialOrigin] = useState('')
  const [bilingual, setBilingual] = useState(false)
  const [peek, setPeek] = useState(false)
  const [aiOpen, setAiOpen] = useState(false)
  const [aiUrl, setAiUrl] = useState('')
  const [aiModel, setAiModel] = useState('')
  const [aiProfiles, setAiProfiles] = useState<
    { id: string; name: string; url: string; model: string; has_key: boolean }[]
  >([])
  const [aiActive, setAiActive] = useState('')
  const [aiKey, setAiKey] = useState('')
  const [aiKeySet, setAiKeySet] = useState(false)
  const [aiPrompt, setAiPrompt] = useState('')
  const [aiTurns, setAiTurns] = useState<AiTurn[]>([])
  const [aiDraft, setAiDraft] = useState('')
  const [aiBusy, setAiBusy] = useState(false)
  const [aiTemp, setAiTemp] = useState(false)
  const [aiSession, setAiSession] = useState<number | null>(null)
  const [aiConfirm, setAiConfirm] = useState(false)
  const [aiPending, setAiPending] = useState<{ prompt: string; regenerate: boolean }>()
  const aiToken = useRef(0)
  const aiRev = useRef(-1)
  const [scroll, setScroll] = useState<ScrollState | null>(null)
  const scrollRun = useRef(false)
  const [rec, setRec] = useState<{
    phase: 'count' | 'run' | 'pause' | 'done'
    left: number
    path: string
    confirm: boolean
  } | null>(null)
  const [prefs, setPrefs] = useState(recordPrefs)
  const [recTime, setRecTime] = useState(0)
  const recToken = useRef(0)
  const recBusy = useRef(false)
  const [inkOn, setInkOn] = useState(false)
  const [sizeEdit, setSizeEdit] = useState(false)
  const [sizeLock, setSizeLock] = useState(true)
  const [sizeDraft, setSizeDraft] = useState({ w: '', h: '' })
  const [lens, setLens] = useState({ zoom: 1, x: 0, y: 0 })
  const pan = useRef<{ pointer: number; x: number; y: number; lensX: number; lensY: number } | undefined>(undefined)
  useEffect(() => {
    if (!notice) return
    const timer = setTimeout(() => setNotice(''), 1500)
    return () => clearTimeout(timer)
  }, [notice])
  const canvas = useRef<HTMLCanvasElement>(null)
  const glowCanvas = useRef<HTMLCanvasElement>(null)
  const source = useRef<ImageData | null>(null)
  const locked = useRef(false)
  const [width, height] = size
  const fitted = meta
    ? fit(meta, width, height, meta.source === 'screen', !!pin)
    : { x: 0, y: 0, w: 1, h: 1 }
  const view = pin?.history ? lensView(fitted, lens.zoom, lens.x, lens.y) : fitted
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
  const panel = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const el = panel.current
    const parent = el?.parentElement
    const activeButton = parent?.querySelector<HTMLElement>(':scope > button[aria-pressed=true]')
    if (el && parent && activeButton) {
      const center = activeButton.offsetLeft + activeButton.offsetWidth / 2
      el.style.left =
        clamp(center - el.offsetWidth / 2, 0, Math.max(0, parent.offsetWidth - el.offsetWidth)) +
        'px'
    }
  }, [mode, focus, writing !== undefined, width, !!drag])
  const bar = rect ? position(rect, width, height, !!mode, !!pin && !pin.history) : null
  const style = { left: view.x, top: view.y, width: view.w, height: view.h }
  const project = (x: number, y: number) => toPixel([x, y], view, meta!)
  const hideTools = !!drag || !data.region
  const close = () => {
    if (locked.current) return
    void (async () => {
      if (scroll || scrollRun.current) {
        scrollRun.current = false
        await native.scrollCancel(id).catch(() => {})
        setScroll(null)
      }
      if (rec) {
        recToken.current += 1
        await native.recordCancel().catch(() => {})
        setInkOn(false)
        setRec(null)
      }
      if (pin) await pin.finish().catch((e) => setError(errorText(e)))
      else await native.cancel(id)
    })()
  }
  const beginRecord = () => {
    if (pin || !data.region || rec) return
    setRecTime(0)
    setRec({ phase: 'count', left: prefs.countdown ? 3 : 0, path: '', confirm: false })
  }
  const startRecord = async () => {
    if (recBusy.current || pin || !data.region) return
    const token = recToken.current
    recBusy.current = true
    setRec((value) => (value ? { ...value, phase: 'run', left: 0 } : value))
    await new Promise<void>((resolve) =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
    )
    if (token !== recToken.current) {
      recBusy.current = false
      return
    }
    try {
      const path = await native.recordStart(
        id,
        data.revision,
        prefs.cursor,
        prefs.cursorStyle,
        prefs.format,
        prefs.zoom,
        prefs.clicks,
        prefs.spotlight,
        prefs.trail,
        prefs.keys,
        prefs.keyPos,
        prefs.inset,
        prefs.format === 'mp4' && prefs.system,
        prefs.format === 'mp4' && prefs.mic,
        prefs.scale,
        prefs.quality,
      )
      if (token !== recToken.current) {
        await native.recordCancel().catch(() => {})
        return
      }
      setRec((value) => (value?.phase === 'run' ? { ...value, path } : value))
    } catch (e) {
      if (token === recToken.current) {
        setError(errorText(e))
        setRec(null)
      }
    } finally {
      recBusy.current = false
    }
  }
  const pauseRecord = async () => {
    try {
      if (rec?.phase === 'pause') {
        await native.recordResume()
        setRec((value) => (value ? { ...value, phase: 'run' } : value))
      } else {
        await native.recordPause()
        setRec((value) => (value ? { ...value, phase: 'pause' } : value))
      }
    } catch (e) {
      setError(errorText(e))
    }
  }
  const stopRecord = async () => {
    if (recBusy.current) return
    recBusy.current = true
    try {
      const path = await native.recordStop()
      setInkOn(false)
      setRecTime(0)
      setRec({ phase: 'done', left: 0, path, confirm: false })
    } catch (e) {
      setError(errorText(e))
      setRec(null)
    } finally {
      recBusy.current = false
    }
  }
  const cancelRecord = async () => {
    recToken.current += 1
    await native.recordCancel().catch(() => {})
    setInkOn(false)
    setRec(null)
  }
  const toggleInk = async () => {
    try {
      if (inkOn) {
        await native.recordInkClose()
        setInkOn(false)
      } else {
        await native.recordInkOpen(id)
        setInkOn(true)
      }
    } catch (e) {
      setError(errorText(e))
    }
  }
  const commitSize = () => {
    if (!data.region || !meta) {
      setSizeEdit(false)
      return
    }
    let w = clamp(Math.round(Number(sizeDraft.w)), 1, meta.width - data.region.x)
    let h = clamp(Math.round(Number(sizeDraft.h)), 1, meta.height - data.region.y)
    if (sizeLock && data.region.w > 0 && data.region.h > 0) {
      h = clamp(Math.round((w * data.region.h) / data.region.w), 1, meta.height - data.region.y)
      if (h === meta.height - data.region.y)
        w = clamp(Math.round((h * data.region.w) / data.region.h), 1, meta.width - data.region.x)
    }
    setSizeEdit(false)
    if (!Number.isFinite(w) || !Number.isFinite(h)) return
    if (w === data.region.w && h === data.region.h) return
    void apply({ op: 'select', value: { ...data.region, w, h } })
  }
  useEffect(() => {
    async function ready() {
      if (pin) {
        const { image } = pin
        const base = canvas.current!
        base.width = image.width
        base.height = image.height
        base.getContext('2d')!.putImageData(image, 0, 0)
        source.current = image
        setMeta({
          id,
          width: image.width,
          height: image.height,
          glow: false,
          multi: false,
          windows: [],
          contents: [],
          source: 'pin',
        })
        setGlow(false)
        return
      }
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
    ready().catch(() => (pin ? pin.finish() : native.loadFailed(id)))
    return () => window.removeEventListener('resize', measure)
  }, [id])
  useEffect(() => {
    if (pin) return
    let stop: (() => void) | undefined
    let dead = false
    const refresh = () => {
      if (dead || data.region) return
      void native.meta(id).then((details) => {
        if (!dead && !data.region) setMeta(details)
      })
    }
    void native.onContents(refresh).then((fn) => {
      if (dead) fn()
      else stop = fn
    })
    refresh()
    return () => {
      dead = true
      stop?.()
    }
  }, [id, pin, data.region])
  const quietGlow = !!(mode || (!data.region && !drag))
  useEffect(() => {
    if (pin || !glow || !rect || !native.available) {
      setSkslGlow(false)
      return
    }
    let dead = false
    let frame = 0
    let busy = false
    const started = performance.now()
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    const pad = 24
    const paint = async (now: number) => {
      if (dead || busy) return
      busy = true
      try {
        const raw = await native.glowOverlay(
          id,
          rect.w,
          rect.h,
          pad,
          reduced ? 0 : ((now - started) / 1000) % 6,
        )
        if (dead) return
        const view = new DataView(raw)
        const width = view.getUint32(0, true)
        const height = view.getUint32(4, true)
        const pixels = new Uint8ClampedArray(raw, 8)
        const el = glowCanvas.current
        if (!el || pixels.length !== width * height * 4) return
        el.width = width
        el.height = height
        el.getContext('2d')!.putImageData(new ImageData(pixels, width, height), 0, 0)
        setSkslGlow(true)
      } catch {
        if (!dead) setSkslGlow(false)
      } finally {
        busy = false
      }
    }
    const tick = (now: number) => {
      if (dead) return
      void paint(now)
      if (!reduced) frame = requestAnimationFrame(tick)
    }
    const stop = () => {
      dead = true
      cancelAnimationFrame(frame)
    }
    ;(window as Window & { __glowsnipStopGlow?: () => void }).__glowsnipStopGlow = stop
    frame = requestAnimationFrame(tick)
    return () => {
      stop()
      const host = window as Window & { __glowsnipStopGlow?: () => void }
      if (host.__glowsnipStopGlow === stop) delete host.__glowsnipStopGlow
    }
  }, [id, pin, glow, rect?.w, rect?.h, quietGlow])

  const pendingMask = isMask(drag?.mark?.tool) ? drag?.mark : undefined
  const pendingIndex = pendingMask ? drag?.editing?.index : undefined
  const masks = useMemo(() => {
    const marks = data.marks.filter((m) => isMask(m.tool))
    if (!pendingMask) return marks
    if (pendingIndex === undefined) return [...marks, pendingMask]
    return marks.map((m) => (m === data.marks[pendingIndex] ? pendingMask : m))
  }, [data.marks, pendingMask, pendingIndex])
  const draggingMasks = !!(pendingMask || draft)
  const loupeKey = useMemo(() => {
    const parts: string[] = []
    data.marks.forEach((mark, index) => {
      const live = drag?.editing?.index === index && drag.mark ? drag.mark : mark
      if (live.tool === 'loupe')
        parts.push([index, live.points, live.weight, live.color].join(':'))
    })
    if (drag?.mark?.tool === 'loupe' && !drag.editing)
      parts.push(['draft', drag.mark.points, drag.mark.weight, drag.mark.color].join(':'))
    return parts.join('|')
  }, [data.marks, drag])
  useLayoutEffect(() => {
    if (!source.current || !canvas.current || !selected) return
    const restore = masks.length
      ? previewMasks(
          canvas.current.getContext('2d')!,
          source.current,
          selected,
          masks,
          draggingMasks,
        )
      : undefined
    if (loupeKey) {
      const sample = canvas.current
        .getContext('2d')!
        .getImageData(selected.x, selected.y, selected.w, selected.h)
      canvas.current.parentElement?.querySelectorAll('image[data-loupe]').forEach((node) => {
        paintLoupe(node as SVGImageElement, sample.data, selected)
      })
    }
    return restore
  }, [masks, selected, draggingMasks, loupeKey])

  // The hit order matches the exported image: filters, solid covers, then annotations.
  const { layers, next: nextNumber } = useMemo(() => {
    const rank = (m: Mark) => (m.tool === 'cover' ? 1 : isMask(m.tool) ? 0 : 2)
    const numbered = numberedLayers(data.marks)
    numbered.layers.sort((a, b) => rank(a.mark) - rank(b.mark))
    return numbered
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

  // Start pointer capture synchronously, even when the user releases before IPC returns.
  const ownership = useRef<Promise<boolean> | null>(null)
  const hovering = useRef(false)
  function claimScreen() {
    if (!meta?.multi) return
    ownership.current ??= native.activateScreen(id, true).then(
      () => {
        setMeta((prev) => (prev ? { ...prev, multi: false } : prev))
        return true
      },
      (e) => {
        ownership.current = null
        if (e !== 'stale') setError(errorText(e))
        return false
      },
    )
    return ownership.current
  }

  async function apply(action: Action) {
    if (locked.current) return
    locked.current = true
    setError('')
    try {
      if (meta?.multi && (action.op !== 'select' || !(await claimScreen()))) return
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
  function chooseVariant(kind: Tool) {
    if (current && focus !== undefined) {
      if (current.tool === kind) return
      const weight = isStroke(kind) ? physical(kind, styleFor(kind).weight, sx) : current.weight
      void apply({
        op: 'replace',
        value: { index: focus, mark: { ...current, tool: kind, weight } },
      })
    } else {
      setVariants({ ...variants, [group(kind)]: kind })
      setTool(kind)
    }
  }
  function changeStyle(
    style: { color: number } | { weight: number } | { fill: number | null },
  ) {
    if (current && focus !== undefined && data.region) {
      let mark = current
      if ('weight' in style) {
        const weight = physical(current.tool, style.weight, sx)
        mark = isNumber(current.tool)
          ? resizeNumber(current, weight, data.region)
          : { ...current, weight }
      } else mark = { ...current, ...style }
      void apply({ op: 'replace', value: { index: focus, mark } })
    } else if (tool === 'cover' && 'color' in style) setCoverColor(style.color)
    else if (tool) setStyles({ ...styles, [tool]: { ...styleFor(tool), ...style } })
  }
  function delivered(file: boolean): Output {
    const prefs = readPrefs()
    return {
      format: file ? prefs.format : 'png',
      scale: file ? prefs.scale : prefs.copyScale,
      width: 0,
      height: 0,
      quality: prefs.quality,
      pixelScale: meta?.source === 'screen' ? Math.max(1, Number(sx.toFixed(4))) : 1,
    }
  }
  async function readText() {
    if (!data.region || active.current || locked.current) return
    const next = writing ? await finishText() : data
    if (!next?.region) return
    setError('')
    setOcrBusy(true)
    try {
      const source = pin?.history ? 'draft' : pin ? 'pin' : 'capture'
      const lines =
        preview && previewRev.current === next.revision
          ? preview
          : await native.recognize(source, id, next.revision)
      const found = await native.scanCodes(source, id, next.revision).catch(() => [])
      setOcr(lines)
      setPreview(lines)
      previewRev.current = next.revision
      setCodes(found)
      setOcrLine(null)
      setOcrWord(null)
      setOcrText(lines.map((line) => line.text).join('\n'))
    } catch (e) {
      setError(errorText(e))
    } finally {
      setOcrBusy(false)
    }
  }
  async function openTranslate() {
    if (!data.region) return
    setError('')
    setTranslateOpen(true)
    try {
      const config = await native.translateConfig()
      setOfficialOrigin(config.origin || '')
      setTranslateUrl(config.url)
      setTranslateFrom(config.source || 'auto')
      setTranslateTo(config.target || 'zh')
      setTranslateKeySet(config.has_key)
      setTranslateProfiles(config.profiles ?? [])
      setTranslateActive(config.active ?? '')
      setTranslateKey('')
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function saveTranslate() {
    try {
      await native.translateSave(
        translateUrl,
        translateFrom,
        translateTo,
        translateKey ? translateKey : null,
      )
      if (translateKey) setTranslateKeySet(true)
      setTranslateKey('')
      setNotice(t('已保存翻译设置', 'Translation settings saved'))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function runTranslate() {
    if (!data.region || translateBusy) return
    const next = writing ? await finishText() : data
    if (!next?.region) return
    if (translateRev === next.revision && translateOut) return
    try {
      const status = await native.accountStatus()
      const official = Boolean(status.origin) && (translateUrl === status.origin || translateUrl.startsWith(status.origin + '/'))
      if (official) {
        if (!status.logged_in) {
          setError(errorText('login'))
          return
        }
        if (!localStorage.getItem('glowsnip.translate.official.warned')) {
          setTranslateConfirm(true)
          return
        }
      }
    } catch (e) {
      if (String(e) !== 'denied') {
        setError(errorText(e))
        return
      }
    }
    setTranslateBusy(true)
    setError('')
    try {
      await native.translateSave(
        translateUrl,
        translateFrom,
        translateTo,
        translateKey ? translateKey : null,
      )
      const source = pin?.history ? 'draft' : pin ? 'pin' : 'capture'
      const result = await native.translateText(source, id, next.revision)
      setTranslateSource(result.source)
      setTranslateOut(result.translated)
      setTranslateRev(next.revision)
      setPeek(false)
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    } finally {
      setTranslateBusy(false)
    }
  }
  async function outputTranslate(asPin: boolean) {
    if (!translateOut || translateRev !== data.revision || translateBusy) return
    setTranslateBusy(true)
    setError('')
    try {
      const source = pin?.history ? 'draft' : pin ? 'pin' : 'capture'
      await native.translateOutput(source, id, data.revision, translateOut, asPin)
      setNotice(
        asPin ? t('已贴出译图', 'Translated image pinned') : t('已保存译图', 'Translated image saved'),
      )
    } catch (e) {
      if (String(e) !== 'denied' && String(e) !== 'dismissed') setError(errorText(e))
    } finally {
      setTranslateBusy(false)
    }
  }
  async function openAi() {
    if (!data.region) return
    setError('')
    setAiOpen(true)
    try {
      const config = await native.aiConfig()
      setOfficialOrigin(config.origin || '')
      setAiUrl(config.url)
      setAiModel(config.model)
      setAiKeySet(config.has_key)
      setAiProfiles(config.profiles ?? [])
      setAiActive(config.active ?? '')
      setAiKey('')
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function saveAi() {
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      if (aiKey) setAiKeySet(true)
      setAiKey('')
      setNotice(t('已保存 AI 设置', 'AI settings saved'))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function testAi() {
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      await native.aiTest()
      setNotice(t('服务已响应', 'The service responded'))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  function hostOf(url: string) {
    try {
      return new URL(url).host
    } catch {
      return url
    }
  }
  async function applyAiConfig() {
    const config = await native.aiConfig()
    setOfficialOrigin(config.origin || officialOrigin)
    setAiUrl(config.url)
    setAiModel(config.model)
    setAiKeySet(config.has_key)
    setAiProfiles(config.profiles ?? [])
    setAiActive(config.active ?? '')
    setAiKey('')
  }
  async function selectAi(id: string) {
    if (!id) return
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      await native.aiSelect(id)
      await applyAiConfig()
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function addAi() {
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      await native.aiAdd(t('配置', 'Profile') + ' ' + ((aiProfiles.length || 0) + 1))
      await applyAiConfig()
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function removeAi() {
    if (!aiActive) return
    try {
      await native.aiRemove(aiActive)
      await applyAiConfig()
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function askAi(prompt: string, regenerate = false) {
    const text = prompt.trim()
    if (!data.region || aiBusy || !text) return
    try {
      const status = await native.accountStatus()
      const official = Boolean(status.origin) && (aiUrl === status.origin || aiUrl.startsWith(status.origin + '/'))
      if (official && !status.logged_in) {
        setError(errorText('login'))
        return
      }
      if (official && !localStorage.getItem('glowsnip.ai.official.warned')) {
        setAiPending({ prompt: text, regenerate })
        setAiConfirm(true)
        return
      }
    } catch (e) {
      if (String(e) !== 'denied') {
        setError(errorText(e))
        return
      }
    }
    if (!localStorage.getItem('glowsnip.ai.warned') && !localStorage.getItem('glowsnip.ai.official.warned')) {
      setAiPending({ prompt: text, regenerate })
      setAiConfirm(true)
      return
    }
    const next = writing ? await finishText() : data
    if (!next?.region) return
    if (aiRev.current !== next.revision) {
      setAiTurns([])
      setAiSession(null)
      aiRev.current = next.revision
    }
    const token = Date.now()
    aiToken.current = token
    setAiBusy(true)
    setAiDraft('')
    setError('')
    setAiPrompt('')
    let stop = () => {}
    try {
      await native.aiSave(aiUrl, aiModel, aiKey ? aiKey : null)
      const unlisten = await native.onAiDelta((got, delta) => {
        if (got === token) setAiDraft((prev) => prev + delta)
      })
      stop = unlisten
      const source = pin?.history ? 'draft' : pin ? 'pin' : 'capture'
      const answer = await native.aiAsk(
        source,
        id,
        next.revision,
        text,
        aiSession,
        aiTemp,
        token,
        regenerate,
      )
      if (aiToken.current !== token) return
      setAiSession(answer.session)
      setAiTurns((prev) => {
        const base = regenerate ? prev.slice(0, -2) : prev
        return [...base, { role: 'user', text }, { role: 'assistant', text: answer.text }]
      })
      setAiDraft('')
    } catch (e) {
      if (String(e) !== 'denied' && String(e) !== 'stopped') setError(errorText(e))
    } finally {
      stop()
      setAiBusy(false)
    }
  }
  async function closeAi() {
    setAiOpen(false)
    if (aiTemp && aiSession) {
      try {
        await native.aiDelete(aiSession)
      } catch {
        /* Temporary sessions stay unreachable from the library if delete fails. */
      }
    }
    if (aiTemp) {
      setAiTurns([])
      setAiSession(null)
    }
  }
  async function copyRecognized(text: string) {
    try {
      await native.copyText(text)
      setNotice(t('已复制文字', 'Text copied'))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function stopScroll(view: ScrollState) {
    scrollRun.current = false
    try {
      await native.scrollHold(id)
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
    setScroll({ ...view, phase: view.phase === 'run' ? 'ready' : view.phase })
  }
  async function runScroll(forward: boolean) {
    scrollRun.current = true
    setScroll((current) => (current ? { ...current, phase: 'run' } : current))
    let stills = 0
    let steps = 0
    try {
      while (scrollRun.current && steps < 48) {
        const view = await native.scrollStep(id, forward)
        steps += 1
        if (!scrollRun.current || steps >= 48) {
          await stopScroll(view)
          return
        }
        if (view.phase === 'still' && stills < 1) {
          stills += 1
          setScroll(view)
          continue
        }
        if (view.phase !== 'run') {
          await stopScroll(view)
          return
        }
        stills = 0
        setScroll(view)
      }
    } catch (e) {
      scrollRun.current = false
      setScroll(null)
      if (String(e) !== 'denied') setError(errorText(e))
      await native.scrollCancel(id).catch(() => {})
    }
  }
  async function beginScroll() {
    if (!data.region || pin || active.current || locked.current) return
    const next = writing ? await finishText() : data
    if (!next?.region) return
    setError('')
    setOcr(null)
    try {
      const view = await native.scrollBegin(id, next.revision)
      setScroll(view)
      void runScroll(true)
    } catch (e) {
      setError(errorText(e))
    }
  }
  async function oneScroll(forward: boolean) {
    if (scrollRun.current) return
    try {
      const view = await native.scrollStep(id, forward)
      await stopScroll(view)
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  async function finishScroll() {
    scrollRun.current = false
    try {
      const edit = await native.scrollFinish(id)
      const details = await native.meta(id)
      const raw = await native.pixels(id)
      const base = canvas.current!
      base.width = details.width
      base.height = details.height
      source.current = new ImageData(new Uint8ClampedArray(raw), base.width, base.height)
      base.getContext('2d')!.putImageData(source.current, 0, 0)
      setMeta(details)
      setData(edit)
      setFocus(undefined)
      setOcr(null)
      setScroll(null)
    } catch (e) {
      setError(errorText(e))
    }
  }
  async function beginSave() {
    if (!data.region || active.current || locked.current) return
    if (writing && !(await finishText())) return
    setSheet(true)
  }
  async function output(
    save: boolean,
    stick = false,
    copyDraft = false,
    file?: Output,
    quick = false,
  ) {
    if (!data.region || active.current || locked.current) return
    const next = writing ? await finishText() : data
    if (!next) return
    const choice = file ?? delivered(save)
    locked.current = true
    setError('')
    try {
      if (pin?.history && (save || copyDraft)) {
        await native.draftOutput(id, next.revision, save, choice, quick)
        setNotice(save ? t('已另存', 'Saved') : t('已复制', 'Copied'))
      } else if (pin) await pin.finish(next.revision)
      else if (stick) await native.pin(id, next.revision)
      else await native.export(id, next.revision, save, choice, quick)
    } catch (e) {
      if (e !== 'dismissed') setError(errorText(e))
    } finally {
      locked.current = false
    }
  }
  function candidates(p: Point) {
    const seen = new Set<string>()
    const add = (list: Region[], r: Region) => {
      const key = [r.x, r.y, r.w, r.h].join(',')
      if (!seen.has(key)) {
        seen.add(key)
        list.push(r)
      }
    }
    const found: Region[] = []
    for (const r of [...(meta!.contents ?? [])]
      .filter((item) => contains(item, p))
      .sort((a, b) => a.w * a.h - b.w * b.h))
      add(found, r)
    for (const r of meta!.windows.filter((item) => contains(item, p))) add(found, r)
    add(found, full(meta!))
    return found
  }

  function pixel(x: number, y: number): Point {
    return [
      clamp(Math.floor((x - view.x) * sx), 0, meta!.width - 1),
      clamp(Math.floor((y - view.y) * sy), 0, meta!.height - 1),
    ]
  }
  async function copyPixel(p: Point, exit: boolean) {
    if (locked.current || pin || data.revision || data.region || !meta) return
    locked.current = true
    setError('')
    try {
      if (picker && meta.multi && !(await claimScreen())) return
      await native.pick(id, ...p, colorMode)
      if (exit) await native.cancel(id)
      else setPicked(t('已复制', 'Copied') + ' · ' + p.join(', '))
    } catch (e) {
      setError(errorText(e))
    } finally {
      locked.current = false
    }
  }
  function start(e: ReactPointer<HTMLDivElement>) {
    if (e.button !== 0 || !meta || locked.current || active.current) return
    if (picker) {
      const stationary = cursor && cursor[0] === e.clientX && cursor[1] === e.clientY
      void copyPixel(stationary && fine ? fine : pixel(e.clientX, e.clientY), !e.shiftKey)
      return
    }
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
    if (!origin && meta.multi) void claimScreen()
    setFocus(editing?.index)
    if (pin?.history && !editing && !tool) {
      e.preventDefault()
      pan.current = {
        pointer: e.pointerId,
        x: e.clientX,
        y: e.clientY,
        lensX: lens.x,
        lensY: lens.y,
      }
      try {
        e.currentTarget.setPointerCapture(e.pointerId)
      } catch {
        /* Window listeners still own this gesture. */
      }
      return
    }
    if (tool === 'text' && origin && !side && !editing) {
      e.preventDefault()
      setError('')
      setWriting({ ...textStyle, at: p, value: '' })
      return
    }
    let mark: Mark | undefined
    if (tool && origin && !side && !editing) {
      const defaults = styleFor(tool)
      mark = {
        tool,
        color: isMask(tool) ? coverColor : defaults.color,
        weight: isMask(tool) ? maskWeight(tool) : physical(tool, defaults.weight, sx),
        points: [p, p],
        ...(isClosed(tool) && defaults.fill != null ? { fill: defaults.fill } : {}),
      }
      if (isNumber(tool)) mark = placeNumber(mark, p, origin)
    }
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
    if (meta.multi && !hovering.current && !e.buttons && !ownership.current) {
      hovering.current = true
      void native.activateScreen(id, false).catch(() => {
        hovering.current = false
      })
    }
    const here = contains(view, [e.clientX, e.clientY])
    setCursor(here ? [e.clientX, e.clientY] : undefined)
    setFine(undefined)
    setHover(!picker && here ? candidates(project(e.clientX, e.clientY))[0] : undefined)
  }

  function abortDrag() {
    active.current = undefined
    pan.current = undefined
    setDrag(undefined)
    setDraft(undefined)
  }

  function update(e: PointerEvent) {
    const moving = pan.current
    if (moving && e.pointerId === moving.pointer) {
      setLens((value) => ({
        ...value,
        x: moving.lensX + e.clientX - moving.x,
        y: moving.lensY + e.clientY - moving.y,
      }))
      if (e.type === 'pointerup' || e.buttons === 0) pan.current = undefined
      return
    }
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
          !isStroke(m.tool) &&
          !isNumber(m.tool) &&
          (isSegment(m.tool) ? x === a && y === b : x === a || y === b)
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
    setLens({ zoom: 1, x: 0, y: 0 })
  }, [id])
  useEffect(() => {
    if (!pin?.history) return
    const el = canvas.current?.parentElement
    if (!el) return
    const wheel = (e: WheelEvent) => {
      e.preventDefault()
      setLens((value) =>
        zoomLens(fitted, value.zoom, value.x, value.y, e.clientX, e.clientY, e.deltaY < 0 ? 1.1 : 1 / 1.1),
      )
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  }, [pin?.history, fitted.x, fitted.y, fitted.w, fitted.h])
  useEffect(() => {
    const pointer = (e: PointerEvent) => updateRef.current(e)
    const cancel = (e: PointerEvent) => {
      if (active.current?.pointer === e.pointerId || pan.current?.pointer === e.pointerId) abortDrag()
    }
    const blur = () => {
      if (active.current || pan.current) abortDrag()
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
  useEffect(() => {
    if (rec?.phase !== 'count') return
    if (rec.left <= 0) {
      void startRecord()
      return
    }
    const timer = window.setTimeout(() => {
      setRec((value) => (value?.phase === 'count' ? { ...value, left: value.left - 1 } : value))
    }, 1000)
    return () => window.clearTimeout(timer)
  }, [rec])
  useEffect(() => {
    if (rec?.phase !== 'run') return
    const timer = window.setInterval(() => setRecTime((value) => value + 1), 1000)
    return () => window.clearInterval(timer)
  }, [rec?.phase])
  useEffect(() => {
    try {
      globalThis.localStorage?.setItem('glowsnip.record', JSON.stringify(prefs))
    } catch {
      /* The recording choice stays in memory when storage is blocked. */
    }
  }, [prefs])
  useEffect(() => {
    if (rec?.phase !== 'done' || !rec.path || !prefs.preview) {
      setRecUrl((url) => {
        if (url) URL.revokeObjectURL(url)
        return ''
      })
      return
    }
    let stop = false
    let created = ''
    void native
      .recordPreview(rec.path)
      .then((raw) => {
        if (stop) return
        created = URL.createObjectURL(
          new Blob([raw], { type: rec.path.endsWith('.gif') ? 'image/gif' : 'video/mp4' }),
        )
        setRecUrl(created)
      })
      .catch(() => {})
    return () => {
      stop = true
      if (created) URL.revokeObjectURL(created)
    }
  }, [rec?.phase, rec?.path, prefs.preview])
  useEffect(() => {
    const cap = prefs.format === 'gif' ? 60 : 600
    const limit = prefs.seconds > 0 ? Math.min(prefs.seconds, cap) : cap
    if (rec?.phase === 'run' && recTime >= limit) void stopRecord()
  }, [rec?.phase, recTime, prefs.format, prefs.seconds])
  useEffect(() => {
    const typing = (target: EventTarget | null) =>
      target instanceof HTMLElement && !!target.closest('input, textarea, select')
    const down = (e: KeyboardEvent) => {
      if (e.key !== ' ' || e.repeat || typing(e.target)) return
      if (translateOut && translateRev === data.revision) setPeek(true)
    }
    const up = (e: KeyboardEvent) => {
      if (e.key === ' ') setPeek(false)
    }
    window.addEventListener('keydown', down, true)
    window.addEventListener('keyup', up, true)
    return () => {
      window.removeEventListener('keydown', down, true)
      window.removeEventListener('keyup', up, true)
    }
  }, [translateOut, translateRev, data.revision])
  useEffect(() => {
    if (translateRev >= 0 && translateRev !== data.revision) {
      setTranslateOut('')
      setTranslateSource('')
      setTranslateRev(-1)
      setPeek(false)
    }
  }, [data.revision, translateRev])
  useEffect(() => {
    setPreview(null)
    setCodes([])
    previewRev.current = -1
  }, [data.revision])
  useEffect(() => {
    if (!data.region || drag || rec || scroll || ocr || ocrBusy) return
    if (localStorage.ocrPreview === 'off') return
    const revision = data.revision
    let stop = false
    const timer = window.setTimeout(() => {
      void native.smokeMode().catch(() => true).then((smoke) => {
        if (stop || smoke) return
        const source = pin?.history ? 'draft' : pin ? 'pin' : 'capture'
        void native.recognize(source, id, revision).then((lines) => {
          if (stop) return
          setPreview(lines)
          previewRev.current = revision
        })
        void native.scanCodes(source, id, revision).then((found) => {
          if (!stop) setCodes(found)
        })
      })
    }, 300)
    return () => {
      stop = true
      window.clearTimeout(timer)
    }
  }, [pin, data.region, data.revision, drag, rec, scroll, ocr, ocrBusy, id])
  const intentUsed = useRef(false)
  useEffect(() => {
    if (pin || !data.region || intentUsed.current) return
    intentUsed.current = true
    void native
      .captureIntent()
      .then((intent) => {
        if (intent === 'record') beginRecord()
        else if (intent === 'ocr') void readText()
        else if (intent === 'translate') void openTranslate()
      })
      .catch(() => {})
  }, [pin, data.region])
  useLayoutEffect(() => {
    function keys(e: KeyboardEvent) {
      if (e.isComposing || e.keyCode === 229 || composing.current || !meta) return
      if ((e.target as HTMLElement | null)?.closest?.('.size-edit')) return
      const k = e.key.toLowerCase(),
        cmd = e.ctrlKey || e.metaKey
      if (sheet) {
        if (k === 'escape') {
          e.preventDefault()
          setSheet(false)
        }
        return
      }
      if (ocr) {
        if (k === 'escape') {
          e.preventDefault()
          setOcr(null)
        }
        return
      }
      if (translateOpen) {
        if (k === 'escape') {
          e.preventDefault()
          setTranslateOpen(false)
        } else if (k === ' ' && translateOut && translateRev === data.revision) {
          e.preventDefault()
          setPeek(true)
        }
        return
      }
      if (aiOpen) {
        if (k === 'escape') {
          e.preventDefault()
          void closeAi()
        }
        return
      }
      if (scroll) {
        if (k === 'escape') {
          e.preventDefault()
          if (scrollRun.current) scrollRun.current = false
          else {
            void native.scrollCancel(id)
            setScroll(null)
          }
        }
        return
      }
      if (rec) {
        e.preventDefault()
        if (rec.phase === 'count') {
          if (k === 'escape') void cancelRecord()
          else if (k === 'enter' && !e.repeat) void startRecord()
        } else if (rec.phase === 'done') {
          if (k === 'escape') setRec(null)
        } else if (rec.confirm) {
          if (k === 'enter' && !e.repeat) void cancelRecord()
          else if (k === 'escape') setRec({ ...rec, confirm: false })
        } else if (k === 'escape') setRec({ ...rec, confirm: true })
        else if (k === ' ' && !e.repeat) void pauseRecord()
        else if (k === 'enter' && !e.repeat) void stopRecord()
        return
      }
      if (writing) {
        if (k === 'escape') {
          e.preventDefault()
          discardText()
        } else if (cmd && k === 'enter') {
          e.preventDefault()
          void finishText()
        } else if (cmd && k === 's') {
          e.preventDefault()
          if (e.shiftKey) void output(true, false, false, delivered(true), true)
          else void beginSave()
        }
        return
      }
      if (e.target instanceof HTMLSelectElement && k !== 'escape') return
      if (k === 'escape') {
        e.preventDefault()
        close()
        return
      }
      if (drag || locked.current) return
      if (!pin && !data.region && !cmd && !e.altKey && point && (k === 'tab' || k === 'c')) {
        e.preventDefault()
        if (!e.repeat) {
          if (k === 'tab') setMode((colorMode + 1) % 4)
          else void copyPixel(point, false)
        }
        return
      }
      if (picker) {
        e.preventDefault()
        if (!point) return
        if (k === 'enter' && !e.repeat) void copyPixel(point, !e.shiftKey)
        if (k.startsWith('arrow'))
          setFine([
            clamp(
              point[0] + Number(k === 'arrowright') - Number(k === 'arrowleft'),
              0,
              meta.width - 1,
            ),
            clamp(
              point[1] + Number(k === 'arrowdown') - Number(k === 'arrowup'),
              0,
              meta.height - 1,
            ),
          ])
        return
      }
      if (pin && cmd && k === 'c') {
        e.preventDefault()
        if (pin.history && !e.repeat) void output(false, false, true)
        return
      }
      if (k === 'enter' || (cmd && ['c', 's'].includes(k))) {
        e.preventDefault()
        if (!e.repeat) {
          if (k === 's' && e.shiftKey && (!pin || pin.history))
            void output(true, false, false, delivered(true), true)
          else if (k === 's' && (!pin || pin.history)) void beginSave()
          else void output(k === 's')
        }
        return
      }
      if (!pin && k === 'g' && !cmd) setGlow(!glow)
      if (data.region && !cmd && !e.altKey && !e.repeat && k === 'o') {
        e.preventDefault()
        void readText()
      }
      if (data.region && !cmd && !e.altKey && !e.repeat && k === 't') {
        e.preventDefault()
        void openTranslate()
      }
      if (data.region && !cmd && !e.altKey && !e.repeat && k === 'a') {
        e.preventDefault()
        void openAi()
      }
      if (!pin && data.region && !cmd && !e.altKey && !e.repeat && k === 'l') {
        e.preventDefault()
        void beginScroll()
      }
      if (!pin && data.region && !cmd && !e.altKey && !e.repeat && k === 'r') {
        e.preventDefault()
        beginRecord()
      }
      if (cmd && k === 'a') {
        e.preventDefault()
        if (!pin?.history) void apply({ op: 'select', value: full(meta) })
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
        } else if (!pin?.history) void apply({ op: 'select', value: move(data.region, dx, dy, meta) })
      }
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  })
  const point = cursor && meta ? (fine ?? pixel(...cursor)) : undefined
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
  if (rec && (rec.phase === 'run' || rec.phase === 'pause')) {
    const clock = `${Math.floor(recTime / 60)}:${String(recTime % 60).padStart(2, '0')}`
    return (
      <div className="record-bar" onContextMenu={(e) => e.preventDefault()}>
        <span>{clock}</span>
        <button type="button" onClick={() => void pauseRecord()}>
          {rec.phase === 'pause' ? t('继续', 'Resume') : t('暂停', 'Pause')}
        </button>
        <button type="button" aria-pressed={inkOn} onClick={() => void toggleInk()}>
          {inkOn ? t('结束标注', 'Done') : t('标注', 'Annotate')}
        </button>
        {prefs.format === 'mp4' && (
          <button
            type="button"
            aria-pressed={prefs.mic}
            onClick={() => {
              const next = !prefs.mic
              setPrefs({ ...prefs, mic: next })
              void native.recordMic(next).catch((e) => setError(errorText(e)))
            }}
          >
            {prefs.mic ? t('麦克风开', 'Mic on') : t('麦克风关', 'Mic off')}
          </button>
        )}
        <button type="button" onClick={() => void stopRecord()}>
          {t('停止', 'Stop')}
        </button>
        {rec.confirm ? (
          <button type="button" onClick={() => void cancelRecord()}>
            {t('确认取消', 'Confirm cancel')}
          </button>
        ) : (
          <button type="button" onClick={() => setRec({ ...rec, confirm: true })}>
            {t('取消', 'Cancel')}
          </button>
        )}
      </div>
    )
  }
  return (
    <div
      className="editor"
      onContextMenu={(e) => {
        e.preventDefault()
        if (rec && rec.phase !== 'done') return
        if (writing) {
          if (!composing.current) discardText()
        } else if (translateOpen) {
          setTranslateOpen(false)
        } else if (aiOpen) {
          void closeAi()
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
        onPointerLeave={() => {
          hovering.current = false
          if (!active.current && !data.region) {
            setCursor(undefined)
            setHover(undefined)
          }
        }}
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
          if (pin?.history) return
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
              {!pin && data.region && !mode && (
                <rect
                  className="crop-hit"
                  x={data.region.x}
                  y={data.region.y}
                  width={data.region.w}
                  height={data.region.h}
                />
              )}
              {layers.map(({ mark, index, number }) =>
                writing?.index === index ? null : (
                  <MarkPreview
                    key={index}
                    index={index}
                    number={number}
                    scale={sx}
                    mark={drag?.editing?.index === index && drag.mark ? drag.mark : mark}
                  />
                ),
              )}
              {(ocr ?? preview) &&
                data.region &&
                (ocr ?? preview)!.flatMap((line, index) => {
                  const boxes =
                    line.words && line.words.length
                      ? line.words.map((word, wordIndex) => ({
                          key: index + '-' + wordIndex,
                          box: word,
                          word: word.text,
                        }))
                      : [{ key: String(index), box: line, word: null as string | null }]
                  return boxes.map(({ key, box, word }) => (
                    <rect
                      key={key}
                      className={
                        ocrLine === index && (!word || ocrWord === word)
                          ? 'ocr-hit current'
                          : 'ocr-hit'
                      }
                      x={data.region!.x + box.x}
                      y={data.region!.y + box.y}
                      width={box.w}
                      height={box.h}
                      onPointerDown={(e) => e.stopPropagation()}
                      onClick={() => {
                        if (!ocr && preview) {
                          setOcr(preview)
                          setOcrText(preview.map((item) => item.text).join('\n'))
                        }
                        setOcrLine(index)
                        setOcrWord(word)
                      }}
                      onPointerEnter={(e) => {
                        window.clearTimeout(hintTimer.current)
                        const line = (ocr ?? preview)?.[index]
                        if (!line || tool || drag) return
                        hintTimer.current = window.setTimeout(() => {
                          const items = hoverItems(line, ocr ?? preview ?? [], codes)
                          if (items.length) setHint({ x: e.clientX, y: e.clientY, items })
                        }, 300)
                      }}
                      onPointerLeave={() => {
                        window.clearTimeout(hintTimer.current)
                        setHint(undefined)
                      }}
                    />
                  ))
                })}
              {drag?.mark && !drag.editing && (
                <MarkPreview mark={drag.mark} number={nextNumber} scale={sx} />
              )}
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
        {!pin && rect && selected && (
          <div
            className={
              'spot ' +
              (glow ? 'glow' : 'plain') +
              (quietGlow ? ' quiet' : '') +
              (glow && skslGlow ? ' sksl' : '')
            }
            style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
          >
            <div className="light">
              {glow && (
                <canvas
                  ref={glowCanvas}
                  className="glow-ring"
                  style={{ left: -24, top: -24, width: rect.w + 48, height: rect.h + 48 }}
                />
              )}
            </div>
            {glow &&
              (() => {
                const edges = edgeSides(rect, { x: 0, y: 0, w: width, h: height })
                return (
                  (edges.n || edges.s || edges.w || edges.e) && (
                    <div className="edge-hint" aria-hidden="true">
                      {edges.n && <i className="edge-n" />}
                      {edges.s && <i className="edge-s" />}
                      {edges.w && <i className="edge-w" />}
                      {edges.e && <i className="edge-e" />}
                      {edges.n && edges.w && <i className="edge-nw" />}
                      {edges.n && edges.e && <i className="edge-ne" />}
                      {edges.s && edges.w && <i className="edge-sw" />}
                      {edges.s && edges.e && <i className="edge-se" />}
                    </div>
                  )
                )
              })()}
            {sizeEdit && data.region ? (
              <span
                className="tag size-edit"
                style={{ top: rect.y < 34 ? 6 : -34, left: clamp(rect.x, 4, width - 248) - rect.x }}
                onPointerDown={(e) => e.stopPropagation()}
              >
                <input
                  aria-label={t('宽度', 'Width')}
                  value={sizeDraft.w}
                  onChange={(e) => {
                    const w = e.target.value
                    if (!sizeLock || !data.region?.w) {
                      setSizeDraft({ ...sizeDraft, w })
                      return
                    }
                    const next = Math.round(Number(w))
                    setSizeDraft({
                      w,
                      h: Number.isFinite(next)
                        ? String(Math.max(1, Math.round((next * data.region.h) / data.region.w)))
                        : sizeDraft.h,
                    })
                  }}
                  onKeyDown={(e) => {
                    e.stopPropagation()
                    if (e.key === 'Enter') {
                      e.preventDefault()
                      commitSize()
                    } else if (e.key === 'Escape') setSizeEdit(false)
                    else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
                      e.preventDefault()
                      const step = (e.shiftKey ? 10 : 1) * (e.key === 'ArrowUp' ? 1 : -1)
                      const w = String(Math.max(1, Math.round(Number(sizeDraft.w) || 1) + step))
                      if (!sizeLock || !data.region?.w) setSizeDraft({ ...sizeDraft, w })
                      else
                        setSizeDraft({
                          w,
                          h: String(
                            Math.max(1, Math.round((Number(w) * data.region.h) / data.region.w)),
                          ),
                        })
                    }
                  }}
                />
                ×
                <input
                  aria-label={t('高度', 'Height')}
                  value={sizeDraft.h}
                  onChange={(e) => {
                    const h = e.target.value
                    if (!sizeLock || !data.region?.h) {
                      setSizeDraft({ ...sizeDraft, h })
                      return
                    }
                    const next = Math.round(Number(h))
                    setSizeDraft({
                      h,
                      w: Number.isFinite(next)
                        ? String(Math.max(1, Math.round((next * data.region.w) / data.region.h)))
                        : sizeDraft.w,
                    })
                  }}
                  onBlur={commitSize}
                  onKeyDown={(e) => {
                    e.stopPropagation()
                    if (e.key === 'Enter') {
                      e.preventDefault()
                      commitSize()
                    } else if (e.key === 'Escape') setSizeEdit(false)
                    else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
                      e.preventDefault()
                      const step = (e.shiftKey ? 10 : 1) * (e.key === 'ArrowUp' ? 1 : -1)
                      const h = String(Math.max(1, Math.round(Number(sizeDraft.h) || 1) + step))
                      if (!sizeLock || !data.region?.h) setSizeDraft({ ...sizeDraft, h })
                      else
                        setSizeDraft({
                          h,
                          w: String(
                            Math.max(1, Math.round((Number(h) * data.region.w) / data.region.h)),
                          ),
                        })
                    }
                  }}
                />
                <button
                  type="button"
                  aria-pressed={sizeLock}
                  aria-label={t('锁定比例', 'Lock aspect ratio')}
                  title={t('锁定比例', 'Lock aspect ratio')}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => setSizeLock((value) => !value)}
                >
                  {sizeLock ? t('锁定', 'Locked') : t('自由', 'Free')}
                </button>
                　@{+sx.toFixed(2)}x
              </span>
            ) : (
              <span
                className={'tag' + (data.region && !pin ? ' editable' : '')}
                style={{ top: rect.y < 34 ? 6 : -34, left: clamp(rect.x, 4, width - 178) - rect.x }}
                onPointerDown={(e) => {
                  if (!data.region || pin) return
                  e.stopPropagation()
                }}
                onClick={() => {
                  if (!data.region || pin) return
                  setSizeDraft({ w: String(data.region.w), h: String(data.region.h) })
                  setSizeEdit(true)
                }}
              >
                {selected.w} × {selected.h}　@{+sx.toFixed(2)}x
              </span>
            )}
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
            mode={colorMode}
            cursor={fine ? [view.x + fine[0] / sx, view.y + fine[1] / sy] : cursor}
            point={[Math.min(point[0], meta.width - 1), Math.min(point[1], meta.height - 1)]}
            base={canvas.current}
          />
        )}
      {meta && !data.region && !drag && (
        <div className="hint capture-hint">
          <span>
            {picker
              ? t(
                  '单击确认 · 方向键微调 · Shift+单击连续取色',
                  'Click to finish · Arrows to adjust · Shift+click to keep picking',
                )
              : meta.multi
                ? t('移到任一屏 · 单击选窗或拖动框选', 'Click a window or drag on any display')
                : meta.source === 'screen'
                  ? t(
                      '单击选内容 · 滚轮切换 · 拖动框选',
                      'Click content · Wheel to switch · Drag to select',
                    )
                  : t('练习模式 · 拖动框选', 'Practice · Drag to select')}
          </span>
          <span>
            {picked} C {t('复制颜色', 'Copy color')} · Tab {t('格式', 'Format')}
          </span>
          {!picker && (
            <span>
              {mod}+A {meta.multi ? t('全选当前屏', 'This display') : t('全选', 'All')}
            </span>
          )}
          <span>Esc {t('退出', 'Exit')}</span>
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
              className={!Icon || kind === 'mosaic' ? 'tool-group' : undefined}
              title={title}
              aria-label={title}
              aria-pressed={kind === 'mosaic' ? isMask(mode) : !!mode && group(mode) === kind}
              onClick={async () => {
                if (writing && !(await finishText())) return
                setFocus(undefined)
                const next = kind === 'mosaic' ? maskKind : (variants[kind] ?? kind)
                setTool(!current && tool === next ? undefined : next)
              }}
            >
              {Icon ? (
                <Icon />
              ) : (
                <GroupIcon kind={mode && group(mode) === kind ? mode : (variants[kind] ?? kind)} />
              )}
            </button>
          ))}
          <b />
          <button
            title={t('识别文字 (O)', 'Recognize text (O)')}
            aria-label={t('识别文字', 'Recognize text')}
            aria-pressed={ocr !== null}
            disabled={ocrBusy || !data.region}
            onClick={() => void readText()}
          >
            <ScanText />
          </button>
          <button
            title={t('翻译 (T)', 'Translate (T)')}
            aria-label={t('翻译', 'Translate')}
            aria-pressed={translateOpen}
            disabled={!data.region}
            onClick={() => void openTranslate()}
          >
            <Languages />
          </button>
          <button
            title={t('AI 助手 (A)', 'AI assistant (A)')}
            aria-label={t('AI 助手', 'AI assistant')}
            aria-pressed={aiOpen}
            disabled={!data.region}
            onClick={() => void openAi()}
          >
            <Sparkles />
          </button>
          {!pin && (
            <button
              title={t('长截图 (L)', 'Scrolling capture (L)')}
              aria-label={t('长截图', 'Scrolling capture')}
              aria-pressed={scroll !== null}
              disabled={!data.region}
              onClick={() => void beginScroll()}
            >
              <ChevronsDown />
            </button>
          )}
          {!pin && (
            <button
              title={t('录制 (R)', 'Record (R)')}
              aria-label={t('录制', 'Record')}
              disabled={!data.region || rec !== null}
              onClick={beginRecord}
            >
              <Video />
            </button>
          )}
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
          {pin?.history && (
            <>
              <button
                title={t('复制图片', 'Copy image')}
                onClick={() => output(false, false, true)}
              >
                <Copy />
              </button>
              <button
                title={t('另存 · ', 'Save · ') + mod + '+S'}
                onClick={() => void beginSave()}
              >
                <Download />
              </button>
            </>
          )}
          {!pin && (
            <>
              <button
                className="pin-capture"
                title={t('贴到桌面', 'Pin to desktop')}
                aria-label={t('贴到桌面', 'Pin to desktop')}
                onClick={() => output(false, true)}
              >
                <Pin />
              </button>
              <button
                title={t('另存 · ', 'Save · ') + mod + '+S'}
                onClick={() => void beginSave()}
              >
                <Download />
              </button>
            </>
          )}
          <button title={t('取消', 'Cancel')} onClick={close}>
            <X />
          </button>
          <button
            className="complete"
            title={
              pin?.history
                ? t('另存为新记录', 'Save as new capture')
                : pin
                  ? t('应用到贴图', 'Apply to pin')
                  : readPrefs().copyScale
                    ? t('复制并完成', 'Copy and finish') + ' · ' + readPrefs().copyScale + '%'
                    : t('复制并完成', 'Copy and finish')
            }
            onClick={() => output(false)}
          >
            <Check />
          </button>
          {mode && (
            <div
              ref={panel}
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
                <DrawingTools
                  mode={mode}
                  scale={sx}
                  weight={current?.weight ?? physical(mode, styleFor(mode).weight, sx)}
                  choose={chooseVariant}
                  change={(weight) => changeStyle({ weight })}
                />
              )}
              {isClosed(mode) && (
                <>
                  <button
                    title={t('描边', 'Stroke')}
                    aria-label={t('描边', 'Stroke')}
                    aria-pressed={!paintFill}
                    onClick={() => setPaintFill(false)}
                  >
                    <Square />
                  </button>
                  <button
                    title={t('填充', 'Fill')}
                    aria-label={t('填充', 'Fill')}
                    data-fill
                    aria-pressed={paintFill}
                    onClick={() => setPaintFill(true)}
                  >
                    <PaintBucket />
                  </button>
                  {paintFill && (
                    <button
                      title={t('无填充', 'No fill')}
                      aria-label={t('无填充', 'No fill')}
                      aria-pressed={(current?.fill ?? styleFor(mode).fill ?? null) == null}
                      onClick={() => changeStyle({ fill: null })}
                    >
                      <Ban size={15} />
                    </button>
                  )}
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
                    aria-label={
                      (isClosed(mode) && paintFill ? t('填充 ', 'Fill ') : t('颜色 ', 'Color ')) +
                      hex(n)
                    }
                    aria-pressed={
                      n ===
                      (isClosed(mode) && paintFill
                        ? (current?.fill ?? styleFor(mode).fill)
                        : (current?.color ??
                          (mode === 'cover' ? coverColor : activeStyle?.color)))
                    }
                    onClick={() =>
                      changeStyle(isClosed(mode) && paintFill ? { fill: n } : { color: n })
                    }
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
      {rec?.phase === 'count' && (
        <div className="record-count">
          <strong>{rec.left}</strong>
          <div>
            <button
              type="button"
              aria-pressed={prefs.format === 'mp4'}
              onClick={() => setPrefs({ ...prefs, format: 'mp4' })}
            >
              MP4
            </button>
            <button
              type="button"
              aria-pressed={prefs.format === 'gif'}
              onClick={() =>
                setPrefs({
                  ...prefs,
                  format: 'gif',
                  seconds: prefs.seconds > 60 ? 60 : prefs.seconds,
                })
              }
            >
              GIF
            </button>
          </div>
          <label>
            <input
              type="checkbox"
              checked={prefs.cursor}
              onChange={(e) => setPrefs({ ...prefs, cursor: e.target.checked })}
            />
            {t('显示指针', 'Show pointer')}
          </label>
          {prefs.cursor && (
            <label>
              {t('指针样式', 'Pointer style')}
              <select
                value={prefs.cursorStyle}
                aria-label={t('指针样式', 'Pointer style')}
                onChange={(e) =>
                  setPrefs({
                    ...prefs,
                    cursorStyle: e.target.value as RecordPrefs['cursorStyle'],
                  })
                }
              >
                <option value="system">{t('系统', 'System')}</option>
                <option value="ring">{t('圆环', 'Ring')}</option>
                <option value="arrow">{t('箭头', 'Arrow')}</option>
              </select>
            </label>
          )}
          <label>
            <input
              type="checkbox"
              checked={prefs.countdown}
              onChange={(e) => setPrefs({ ...prefs, countdown: e.target.checked })}
            />
            {t('倒计时 3 秒', '3 second countdown')}
          </label>
          <label>
            <input
              type="checkbox"
              checked={prefs.clicks}
              onChange={(e) => setPrefs({ ...prefs, clicks: e.target.checked })}
            />
            {t('点击波纹', 'Click ripples')}
          </label>
          <label>
            <input
              type="checkbox"
              checked={prefs.spotlight}
              onChange={(e) => setPrefs({ ...prefs, spotlight: e.target.checked })}
            />
            {t('聚光灯', 'Spotlight')}
          </label>
          <label>
            <input
              type="checkbox"
              checked={prefs.trail}
              onChange={(e) => setPrefs({ ...prefs, trail: e.target.checked })}
            />
            {t('指针轨迹', 'Pointer trail')}
          </label>
          <label>
            <input
              type="checkbox"
              checked={prefs.keys}
              onChange={(e) => setPrefs({ ...prefs, keys: e.target.checked })}
            />
            {t('显示快捷键', 'Show shortcuts')}
          </label>
          {prefs.keys && (
            <label>
              {t('快捷键位置', 'Shortcut position')}
              <select
                value={prefs.keyPos}
                aria-label={t('快捷键位置', 'Shortcut position')}
                onChange={(e) =>
                  setPrefs({ ...prefs, keyPos: e.target.value === 'top' ? 'top' : 'bottom' })
                }
              >
                <option value="bottom">{t('底部', 'Bottom')}</option>
                <option value="top">{t('顶部', 'Top')}</option>
              </select>
            </label>
          )}
          <label>
            <input
              type="checkbox"
              checked={prefs.inset}
              onChange={(e) => setPrefs({ ...prefs, inset: e.target.checked })}
            />
            {t('局部放大', 'Inset zoom')}
          </label>
          <label>
            <input
              type="checkbox"
              checked={prefs.preview}
              onChange={(e) => setPrefs({ ...prefs, preview: e.target.checked })}
            />
            {t('保存后预览', 'Preview after save')}
          </label>
          <label>
            {t('成片尺寸', 'Output size')}
            <select
              value={prefs.scale}
              aria-label={t('成片尺寸', 'Output size')}
              onChange={(e) => setPrefs({ ...prefs, scale: Number(e.target.value) })}
            >
              <option value={100}>{t('原始', 'Original')}</option>
              <option value={75}>75%</option>
              <option value={50}>50%</option>
            </select>
          </label>
          {prefs.format === 'mp4' && (
            <>
              <label>
                <input
                  type="checkbox"
                  checked={prefs.system}
                  onChange={(e) => setPrefs({ ...prefs, system: e.target.checked })}
                />
                {t('系统声音', 'System sound')}
              </label>
              <label>
                <input
                  type="checkbox"
                  checked={prefs.mic}
                  onChange={(e) => setPrefs({ ...prefs, mic: e.target.checked })}
                />
                {t('麦克风', 'Microphone')}
              </label>
              <label>
                {t('画质', 'Quality')}
                <select
                  value={prefs.quality}
                  aria-label={t('画质', 'Quality')}
                  onChange={(e) => setPrefs({ ...prefs, quality: Number(e.target.value) })}
                >
                  <option value={50}>{t('较低', 'Lower')}</option>
                  <option value={100}>{t('标准', 'Standard')}</option>
                  <option value={150}>{t('较高', 'Higher')}</option>
                </select>
              </label>
            </>
          )}
          <label>
            {t('跟随放大', 'Follow zoom')}
            <select
              value={prefs.zoom}
              aria-label={t('跟随放大', 'Follow zoom')}
              onChange={(e) => setPrefs({ ...prefs, zoom: Number(e.target.value) })}
            >
              <option value={0}>{t('关闭', 'Off')}</option>
              {[1.5, 2, 3, 4].map((n) => (
                <option key={n} value={n}>
                  {n}×
                </option>
              ))}
            </select>
          </label>
          <label>
            {t('定时结束', 'Stop after')}
            <select
              value={prefs.seconds}
              aria-label={t('定时结束', 'Stop after')}
              onChange={(e) => setPrefs({ ...prefs, seconds: Number(e.target.value) })}
            >
              <option value={0}>{t('直到手动停止', 'Until stopped')}</option>
              {[15, 30, 60, 180, 300, 600]
                .filter((n) => prefs.format !== 'gif' || n <= 60)
                .map((n) => (
                  <option key={n} value={n}>
                    {n < 60 ? n + (zh ? ' 秒' : ' s') : n / 60 + (zh ? ' 分钟' : ' min')}
                  </option>
                ))}
            </select>
          </label>
          <div>
            <button type="button" onClick={() => void startRecord()}>
              {t('跳过', 'Skip')}
            </button>
            <button type="button" onClick={() => void cancelRecord()}>
              {t('取消', 'Cancel')}
            </button>
          </div>
        </div>
      )}
      {rec?.phase === 'done' && (
        <div className="record-done">
          <p>{t('录制已保存', 'Recording saved')}</p>
          {recUrl &&
            (rec.path.endsWith('.gif') ? (
              <img className="record-preview" src={recUrl} alt="" />
            ) : (
              <video className="record-preview" src={recUrl} controls />
            ))}
          <div>
            <button type="button" onClick={() => void native.recordShow(rec.path).catch((e) => setError(errorText(e)))}>
              {t('打开文件', 'Open file')}
            </button>
            <button
              type="button"
              onClick={() =>
                void native
                  .recordCopy(rec.path)
                  .then(() => setNotice(t('已复制文件', 'File copied')))
                  .catch((e) => setError(errorText(e)))
              }
            >
              {t('复制文件', 'Copy file')}
            </button>
            <button
              type="button"
              onClick={() =>
                void native.recordSave(rec.path).catch((e) => {
                  if (String(e) !== 'dismissed') setError(errorText(e))
                })
              }
            >
              {t('另存', 'Save as')}
            </button>
            <button type="button" onClick={() => void native.recordFolder(rec.path).catch((e) => setError(errorText(e)))}>
              {t('打开目录', 'Open folder')}
            </button>
            {rec.confirm ? (
              <button type="button" onClick={() => void native.recordDelete(rec.path).then(() => setRec(null)).catch((e) => setError(errorText(e)))}>
                {t('确认删除', 'Confirm delete')}
              </button>
            ) : (
              <button type="button" onClick={() => setRec({ ...rec, confirm: true })}>
                {t('删除', 'Delete')}
              </button>
            )}
            <button type="button" onClick={() => setRec(null)}>
              {t('关闭', 'Close')}
            </button>
          </div>
        </div>
      )}
      {hint && !tool && !drag && (
        <div
          className="ocr-hint"
          style={{ left: hint.x + 12, top: hint.y + 12 }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          {hint.items.map((item) => (
            <button
              key={(item.open ? 'open:' : 'copy:') + item.value}
              type="button"
              onClick={() =>
                void (
                  item.open
                    ? item.path
                      ? native.openPath(item.value)
                      : native.openLink(item.value)
                    : native.copyText(item.value)
                )
                  .then(() =>
                    setNotice(
                      item.open
                        ? item.path
                          ? t('已打开路径', 'Path opened')
                          : t('已打开链接', 'Link opened')
                        : t('已复制', 'Copied'),
                    ),
                  )
                  .catch((e) => setError(errorText(e)))
              }
            >
              {item.open ? t('打开 ', 'Open ') + item.value : item.label}
            </button>
          ))}
        </div>
      )}
      {notice && !error && (
        <div role="status" className="toast">
          {notice}
        </div>
      )}
      {scroll && (
        <ScrollSheet
          view={scroll}
          running={scroll.phase === 'run'}
          pause={() => {
            scrollRun.current = false
          }}
          resume={(forward) => void runScroll(forward)}
          step={(forward) => void oneScroll(forward)}
          apply={(forward, shift) => {
            void native
              .scrollApply(id, forward, shift)
              .then(setScroll)
              .catch((e) => setError(errorText(e)))
          }}
          undo={() => {
            void native
              .scrollUndo(id)
              .then(setScroll)
              .catch((e) => setError(errorText(e)))
          }}
          finish={() => void finishScroll()}
          save={(pdf) => {
            void native.scrollOutput(id, pdf).catch((e) => {
              if (String(e) !== 'denied' && String(e) !== 'dismissed') setError(errorText(e))
            })
          }}
          slices={() => {
            void native.scrollSlices(id).catch((e) => {
              if (String(e) !== 'denied' && String(e) !== 'dismissed') setError(errorText(e))
            })
          }}
          close={() => {
            scrollRun.current = false
            void native.scrollCancel(id)
            setScroll(null)
          }}
        />
      )}
      {translateOut && translateRev === data.revision && !peek && rect && (
        <div
          className="translate-cover"
          style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
          title={translateSource}
        >
          {translateOut}
        </div>
      )}
      {translateOpen && (
        <TranslateSheet
          url={translateUrl}
          origin={officialOrigin}
          sourceLang={translateFrom}
          targetLang={translateTo}
          keySet={translateKeySet}
          apiKey={translateKey}
          sourceText={translateSource}
          translated={translateOut}
          bilingual={bilingual}
          busy={translateBusy}
          ready={!!translateOut && translateRev === data.revision}
          profiles={translateProfiles}
          active={translateActive}
          select={(id) => {
            void native
              .translateSelect(id)
              .then(() => native.translateConfig())
              .then((config) => {
                setOfficialOrigin(config.origin || officialOrigin)
                setTranslateUrl(config.url)
                setTranslateFrom(config.source || 'auto')
                setTranslateTo(config.target || 'zh')
                setTranslateKeySet(config.has_key)
                setTranslateProfiles(config.profiles ?? [])
                setTranslateActive(config.active ?? '')
                setTranslateKey('')
                setTranslateOut('')
              })
              .catch((e) => setError(errorText(e)))
          }}
          add={() => {
            void native
              .translateAdd(t('配置', 'Profile') + ' ' + ((translateProfiles.length || 0) + 1))
              .then(() => native.translateConfig())
              .then((config) => {
                setTranslateUrl(config.url)
                setTranslateProfiles(config.profiles ?? [])
                setTranslateActive(config.active ?? '')
                setTranslateKeySet(config.has_key)
                setTranslateKey('')
              })
              .catch((e) => setError(errorText(e)))
          }}
          remove={() => {
            if (!translateActive) return
            void native
              .translateRemove(translateActive)
              .then(() => native.translateConfig())
              .then((config) => {
                setTranslateUrl(config.url)
                setTranslateProfiles(config.profiles ?? [])
                setTranslateActive(config.active ?? '')
                setTranslateKeySet(config.has_key)
                setTranslateKey('')
              })
              .catch((e) => setError(errorText(e)))
          }}
          setUrl={setTranslateUrl}
          setSourceLang={(lang) => {
            setTranslateFrom(lang)
            setTranslateOut('')
          }}
          setTargetLang={(lang) => {
            setTranslateTo(lang)
            setTranslateOut('')
          }}
          setApiKey={setTranslateKey}
          setBilingual={setBilingual}
          save={() => void saveTranslate()}
          run={() => void runTranslate()}
          copy={() => void copyRecognized(translateOut)}
          saveBitmap={() => void outputTranslate(false)}
          pinBitmap={() => void outputTranslate(true)}
          close={() => setTranslateOpen(false)}
          confirm={translateConfirm}
          accept={() => {
            localStorage.setItem('glowsnip.translate.official.warned', '1')
            setTranslateConfirm(false)
            void runTranslate()
          }}
        />
      )}
      {aiOpen && (
        <AiSheet
          url={aiUrl}
          origin={officialOrigin}
          model={aiModel}
          keySet={aiKeySet}
          apiKey={aiKey}
          prompt={aiPrompt}
          turns={aiTurns}
          draft={aiDraft}
          busy={aiBusy}
          temporary={aiTemp}
          confirm={aiConfirm}
          host={hostOf(aiUrl)}
          profiles={aiProfiles}
          active={aiActive}
          select={(id) => void selectAi(id)}
          add={() => void addAi()}
          remove={() => void removeAi()}
          setUrl={setAiUrl}
          setModel={setAiModel}
          setApiKey={setAiKey}
          setPrompt={setAiPrompt}
          setTemporary={setAiTemp}
          save={() => void saveAi()}
          test={() => void testAi()}
          ask={(prompt, regenerate) => void askAi(prompt, regenerate)}
          stop={() => void native.aiStop()}
          copy={(text) => void copyRecognized(text)}
          accept={() => {
            localStorage.setItem('glowsnip.ai.warned', '1')
            localStorage.setItem('glowsnip.ai.official.warned', '1')
            setAiConfirm(false)
            if (aiPending) void askAi(aiPending.prompt, aiPending.regenerate)
            setAiPending(undefined)
          }}
          close={() => void closeAi()}
        />
      )}
      {ocr && (
        <OcrSheet
          text={ocrText}
          line={ocrLine}
          word={ocrWord}
          busy={ocrBusy}
          lines={ocr}
          codes={codes}
          change={setOcrText}
          copy={(text) => void copyRecognized(text)}
          saveTable={(rows) =>
            void native.saveTable(rows).catch((e) => {
              if (String(e) !== 'denied' && String(e) !== 'dismissed') setError(errorText(e))
            })
          }
          saveText={(text, markdown) =>
            void native.saveText(text, markdown).catch((e) => {
              if (String(e) !== 'denied' && String(e) !== 'dismissed') setError(errorText(e))
            })
          }
          close={() => {
            setOcr(null)
            setOcrWord(null)
          }}
        />
      )}
      {sheet && data.region && (
        <SaveSheet
          width={data.region.w}
          height={data.region.h}
          pixelScale={delivered(true).pixelScale}
          measure={(choice) =>
            native.outputSize(pin?.history ? 'draft' : 'capture', id, data.revision, choice)
          }
          confirm={(choice) => {
            setSheet(false)
            void output(true, false, false, choice)
          }}
          close={() => setSheet(false)}
        />
      )}
      {error && (
        <div role="alert" className="hint">
          {error}
        </div>
      )}
    </div>
  )
}
