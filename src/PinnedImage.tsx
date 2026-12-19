import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import {
  Copy,
  Download,
  Pencil,
  Pin,
  PinOff,
  X,
  Maximize2,
  Lock,
  LockOpen,
  MousePointer2,
  MousePointer2Off,
  Minimize2,
  Expand,
  Ellipsis,
  RotateCw,
  FlipHorizontal,
  FlipVertical,
  Pipette,
  ScanText,
  Languages,
  Sparkles,
  Crop,
  Star,
  EyeOff,
} from 'lucide-react'
import { native, type PinCommand, type PinInfo } from './native'
import { readPrefs, type Output } from './exportSettings'
import { SaveSheet } from './SaveSheet'
import { Editor } from './Editor'
import { PinSmart } from './PinSmart'
import { clamp } from './geometry'
import { colorText } from './colors'
import { t, errorText, mod } from './strings'
import './pin.css'

export function PinnedImage({ id }: { id: number }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const [info, setInfo] = useState<PinInfo>()
  const [image, setImage] = useState<ImageData>()
  const [menu, setMenu] = useState<{ left: number; top: number }>()
  const [notice, setNotice] = useState('')
  const [sheet, setSheet] = useState(false)
  const [smart, setSmart] = useState<'ocr' | 'translate' | 'ai'>()
  const [pick, setPick] = useState(false)
  const [pickMode, setPickMode] = useState(0)
  const handoff = useRef(false)
  const pending = useRef(false)
  const lastPress = useRef({ time: -1000, x: 0, y: 0 })
  const command = (cmd: PinCommand) => native.pinAction(id, cmd)
  async function load(next: PinInfo) {
    const pixels = await native.pinPixels(id)
    setImage(new ImageData(new Uint8ClampedArray(pixels), next.width, next.height))
    setInfo(next)
    setMenu(undefined)
    setNotice('')
  }
  useEffect(() => {
    command({ op: 'info' })
      .then(load)
      .catch(() => command({ op: 'close' }))
  }, [id])
  useEffect(() => {
    const refresh = () => {
      if (!pending.current && !info?.edit) void run({ op: 'info' })
    }
    window.addEventListener('pin-refresh', refresh)
    return () => window.removeEventListener('pin-refresh', refresh)
  }, [info])
  useLayoutEffect(() => {
    if (!canvas.current || !image) return
    const element = canvas.current
    element.width = image.width
    element.height = image.height
    element.getContext('2d')!.putImageData(image, 0, 0)
    if (!handoff.current) {
      handoff.current = true
      command({ op: 'ready' }).catch(() => command({ op: 'close' }))
    }
  }, [image])
  useEffect(() => {
    if (!notice) return
    const timer = setTimeout(() => setNotice(''), 1200)
    return () => clearTimeout(timer)
  }, [notice])

  async function run(cmd: PinCommand) {
    if (pending.current) return
    pending.current = true
    setMenu(undefined)
    try {
      const next = await command(cmd)
      if (cmd.op === 'edit') await load(next)
      else if (cmd.op !== 'close') {
        if (cmd.op === 'turn' || cmd.op === 'flip') await load(next)
        else setInfo(next)
        if (cmd.op === 'zoom' || cmd.op === 'alpha')
          setNotice(
            (cmd.op === 'alpha' ? t('不透明度 ', 'Opacity ') : '') +
              Math.round(cmd.value * 100) +
              '%',
          )
        if (cmd.op === 'through' && next.through)
          setNotice(t('按住 Option / Alt 临时操作', 'Hold Option / Alt to interact'))
        if (cmd.op === 'copy') setNotice(t('已复制', 'Copied'))
        if (cmd.op === 'star') setNotice(t('已收藏', 'Favorited'))
      }
    } catch (e) {
      if (e !== 'dismissed') setNotice(errorText(e))
    } finally {
      pending.current = false
    }
  }
  async function finish(revision?: number) {
    if (pending.current) return
    pending.current = true
    try {
      await load(
        await command(revision === undefined ? { op: 'discard' } : { op: 'commit', revision }),
      )
    } finally {
      pending.current = false
    }
  }
  function copyOutput(): Output {
    const prefs = readPrefs()
    return {
      format: 'png',
      scale: prefs.copyScale,
      width: 0,
      height: 0,
      quality: prefs.quality,
      pixelScale: 1,
    }
  }
  useEffect(() => {
    if (!info || info.edit) return
    function key(e: KeyboardEvent) {
      if (sheet) return
      const k = e.key.toLowerCase()
      if (k === 'escape') {
        if (smart) setSmart(undefined)
        else if (pick) setPick(false)
        else void run({ op: 'close' })
      }
      if (pick && k === 'tab') {
        e.preventDefault()
        setPickMode((mode) => (mode + 1) % 4)
      }
      if ((e.ctrlKey || e.metaKey) && ['s', 'c', 'e'].includes(k)) {
        e.preventDefault()
        if (e.repeat) return
        if (k === 's' && e.shiftKey) {
          const prefs = readPrefs()
          void run({
            op: 'save',
            quick: true,
            output: {
              format: prefs.format,
              scale: prefs.scale,
              width: 0,
              height: 0,
              quality: prefs.quality,
              pixelScale: 1,
            },
          })
        }
        else if (k === 's') setSheet(true)
        else if (k === 'c') void run({ op: 'copy', output: copyOutput() })
        else void run({ op: 'edit' })
      }
    }
    const wheel = (e: WheelEvent) => {
      e.preventDefault()
      if (info.locked || info.folded) return
      const delta = -(e.deltaY || e.deltaX)
      if (!delta) return
      const direction = e.deltaMode === 0 ? clamp(delta / 45, -1, 1) : Math.sign(delta)
      if (e.metaKey || e.ctrlKey)
        void run({ op: 'alpha', value: clamp(info.alpha + direction * 0.05, 0.2, 1) })
      else
        void run({
          op: 'zoom',
          value: clamp(info.zoom * Math.pow(e.shiftKey ? 1.02 : 1.1, direction), 0.1, 5),
          x: clamp(e.clientX / innerWidth, 0, 1),
          y: clamp(e.clientY / innerHeight, 0, 1),
        })
    }
    window.addEventListener('keydown', key)
    window.addEventListener('wheel', wheel, { passive: false })
    return () => {
      window.removeEventListener('keydown', key)
      window.removeEventListener('wheel', wheel)
    }
  }, [info, sheet, smart, pick])
  if (info?.edit && image) return <Editor id={id} pin={{ image, edit: info.edit, finish }} />
  function toggleMenu(x: number, y: number) {
    setMenu(
      menu
        ? undefined
        : {
            left: clamp(x - 52, 4, innerWidth - 108),
            top: clamp(y - 52, 4, Math.max(4, innerHeight - 340)),
          },
    )
  }
  const actions = [
    ['edit', Pencil, t('二次标注', 'Annotate') + ' · ' + mod + '+E'],
    ['crop', Crop, t('裁切', 'Crop')],
    ['star', Star, t('收藏', 'Favorite')],
    ['hide', EyeOff, t('隐藏', 'Hide')],
    ['ocr', ScanText, t('识别文字', 'Recognize text')],
    ['translate', Languages, t('翻译', 'Translate')],
    ['ai', Sparkles, t('AI 助手', 'AI assistant')],
    ['turn', RotateCw, t('顺时针旋转', 'Rotate clockwise')],
    ['flip', FlipHorizontal, t('水平翻转', 'Flip horizontal')],
    ['flipv', FlipVertical, t('垂直翻转', 'Flip vertical')],
    ['pick', Pipette, t('取色', 'Pick color')],
    ['copy', Copy, t('复制', 'Copy') + ' · ' + mod + '+C'],
    ['save', Download, t('保存', 'Save') + ' · ' + mod + '+S'],
    ['zoom', Maximize2, t('恢复原始大小', 'Actual size')],
    [
      'top',
      info?.top ? Pin : PinOff,
      info?.top ? t('取消置顶', 'Unpin') : t('置顶', 'Always on top'),
    ],
    [
      'fold',
      info?.folded ? Expand : Minimize2,
      info?.folded ? t('展开贴图', 'Expand') : t('折叠贴图', 'Collapse'),
    ],
    [
      'lock',
      info?.locked ? Lock : LockOpen,
      info?.locked ? t('解锁贴图', 'Unlock') : t('锁定贴图', 'Lock'),
    ],
    [
      'through',
      info?.through ? MousePointer2 : MousePointer2Off,
      info?.through
        ? t('解除鼠标穿透', 'Disable click-through')
        : t(
            '鼠标穿透 · 按住 Option / Alt 临时操作',
            'Click-through · Hold Option / Alt to interact',
          ),
    ],
    ['close', X, t('关闭贴图', 'Close pin') + ' · Esc'],
  ] as const
  return (
    <main
      className={'pin-view' + (menu ? ' menu-open' : '')}
      onMouseEnter={() => {
        if (info?.through && !pending.current) void run({ op: 'info' })
      }}
      onContextMenu={(e) => {
        e.preventDefault()
        toggleMenu(e.clientX, e.clientY)
      }}
    >
      <canvas
        ref={canvas}
        className="pin-image"
        style={{ cursor: pick ? 'crosshair' : info?.locked ? 'default' : undefined }}
        onMouseDown={(e) => {
          if (e.button !== 0 || !info) return
          if (menu) {
            setMenu(undefined)
            return
          }
          if (pick && image) {
            const box = e.currentTarget.getBoundingClientRect()
            const x = Math.min(
              image.width - 1,
              Math.max(0, Math.floor(((e.clientX - box.left) / box.width) * image.width)),
            )
            const y = Math.min(
              image.height - 1,
              Math.max(0, Math.floor(((e.clientY - box.top) / box.height) * image.height)),
            )
            const i = (y * image.width + x) * 4
            const color = (image.data[i] << 16) | (image.data[i + 1] << 8) | image.data[i + 2]
            void native.copyText(colorText(color, pickMode)).then(
              () => {
                setNotice(colorText(color, pickMode))
                setPick(false)
              },
              (err) => {
                if (String(err) !== 'denied') setNotice(errorText(err))
              },
            )
            return
          }
          if (info.locked) return
          const last = lastPress.current
          if (
            (e.detail === 2 || e.timeStamp - last.time < 350) &&
            Math.hypot(e.screenX - last.x, e.screenY - last.y) < 5
          ) {
            last.time = -1000
            void run({ op: 'fold' })
          } else {
            lastPress.current = { time: e.timeStamp, x: e.screenX, y: e.screenY }
            void run({ op: 'drag', shift: e.shiftKey })
          }
        }}
      />
      {info && (
        <div role="toolbar" className="pin-actions" style={menu}>
          {actions.map(([op, Icon, label]) => (
            <span key={op} className="pin-action">
              {op === 'close' && !menu && (
                <button
                  data-action="more"
                  title={t('更多操作', 'More')}
                  aria-label={t('更多操作', 'More')}
                  onClick={(e) => toggleMenu(e.clientX, e.clientY)}
                >
                  <Ellipsis size={16} />
                </button>
              )}
              <button
                data-action={op}
                disabled={
                  (info.locked &&
                    ['edit', 'crop', 'zoom', 'fold', 'turn', 'flip', 'flipv'].includes(op)) ||
                  (info.folded &&
                    [
                      'edit',
                      'crop',
                      'zoom',
                      'turn',
                      'flip',
                      'flipv',
                      'ocr',
                      'translate',
                      'ai',
                      'pick',
                    ].includes(op))
                }
                aria-label={label}
                title={label}
                aria-pressed={
                  op === 'top'
                    ? info.top
                    : op === 'lock'
                      ? info.locked
                      : op === 'through'
                        ? info.through
                        : op === 'fold'
                          ? info.folded
                          : undefined
                }
                onClick={() => {
                  if (op === 'save') setSheet(true)
                  else if (op === 'copy') void run({ op: 'copy', output: copyOutput() })
                  else if (op === 'ocr' || op === 'translate' || op === 'ai') {
                    setMenu(undefined)
                    setSmart(op)
                  } else if (op === 'turn') void run({ op: 'turn', clockwise: true })
                  else if (op === 'flip') void run({ op: 'flip', horizontal: true })
                  else if (op === 'flipv') void run({ op: 'flip', horizontal: false })
                  else if (op === 'pick') {
                    setMenu(undefined)
                    setPick(true)
                    setNotice(t('单击取色，Tab 切换格式', 'Click to pick, Tab to change format'))
                  }                   else if (op === 'crop') void run({ op: 'edit' })
                  else void run(op === 'zoom' ? { op, value: 1, x: 0.5, y: 0.5 } : { op })
                }}
              >
                <Icon size={16} />
              </button>
            </span>
          ))}
        </div>
      )}
      {sheet && info && (
        <SaveSheet
          width={info.width}
          height={info.height}
          pixelScale={1}
          measure={(choice) => native.outputSize('pin', id, info.revision, choice)}
          confirm={(choice) => {
            setSheet(false)
            void run({ op: 'save', output: choice }).catch((e) => {
              if (String(e) !== 'dismissed') setNotice(errorText(e))
            })
          }}
          close={() => setSheet(false)}
        />
      )}
      {smart && info && (
        <PinSmart id={id} revision={info.revision} mode={smart} close={() => setSmart(undefined)} />
      )}
      {notice && <span role="status">{notice}</span>}
    </main>
  )
}
