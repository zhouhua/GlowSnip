import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Copy, Download, Pencil, Pin, PinOff, X, Maximize2 } from 'lucide-react'
import { native, type PinCommand, type PinInfo } from './native'
import { Editor } from './Editor'
import { clamp } from './geometry'
import { t, errorText, mod } from './strings'
import './pin.css'

export function PinnedImage({ id }: { id: number }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const [info, setInfo] = useState<PinInfo>()
  const [image, setImage] = useState<ImageData>()
  const [menu, setMenu] = useState<{ left: number; top: number }>()
  const [notice, setNotice] = useState('')
  const handoff = useRef(false)
  const pending = useRef(false)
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
        setInfo(next)
        if (cmd.op === 'zoom' || cmd.op === 'alpha')
          setNotice(
            (cmd.op === 'alpha' ? t('不透明度 ', 'Opacity ') : '') +
              Math.round(cmd.value * 100) +
              '%',
          )
        if (cmd.op === 'copy') setNotice(t('已复制', 'Copied'))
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
  useEffect(() => {
    if (!info || info.edit) return
    function key(e: KeyboardEvent) {
      const k = e.key.toLowerCase()
      if (k === 'escape') void run({ op: 'close' })
      if ((e.ctrlKey || e.metaKey) && ['s', 'c', 'e'].includes(k)) {
        e.preventDefault()
        if (!e.repeat) void run({ op: k === 'c' ? 'copy' : k === 's' ? 'save' : 'edit' })
      }
    }
    const wheel = (e: WheelEvent) => {
      e.preventDefault()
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
  }, [info])
  if (info?.edit && image) return <Editor id={id} pin={{ image, edit: info.edit, finish }} />
  const actions = [
    ['edit', Pencil, t('二次标注', 'Annotate') + ' · ' + mod + '+E'],
    ['copy', Copy, t('复制', 'Copy') + ' · ' + mod + '+C'],
    ['save', Download, t('保存', 'Save') + ' · ' + mod + '+S'],
    ['zoom', Maximize2, t('恢复原始大小', 'Actual size')],
    [
      'top',
      info?.top ? Pin : PinOff,
      info?.top ? t('取消置顶', 'Unpin') : t('置顶', 'Always on top'),
    ],
    ['close', X, t('关闭贴图', 'Close pin') + ' · Esc'],
  ] as const
  return (
    <main
      className={'pin-view' + (menu ? ' menu-open' : '')}
      onContextMenu={(e) => {
        e.preventDefault()
        setMenu(
          menu
            ? undefined
            : {
                left: clamp(e.clientX - 52, 4, innerWidth - 108),
                top: clamp(e.clientY - 35, 4, innerHeight - 75),
              },
        )
      }}
    >
      <canvas
        ref={canvas}
        className="pin-image"
        onPointerDown={(e) => {
          if (e.button === 0) {
            setMenu(undefined)
            void run({ op: 'drag' })
          }
        }}
      />
      {info && (
        <div role="toolbar" className="pin-actions" style={menu}>
          {actions.map(([op, Icon, label]) => (
            <button
              key={op}
              data-action={op}
              aria-label={label}
              title={label}
              aria-pressed={op === 'top' ? info.top : undefined}
              onClick={() => run(op === 'zoom' ? { op, value: 1, x: 0.5, y: 0.5 } : { op })}
            >
              <Icon size={16} />
            </button>
          ))}
        </div>
      )}
      {notice && <span role="status">{notice}</span>}
    </main>
  )
}
