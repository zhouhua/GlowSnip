import { useEffect, useRef, useState } from 'react'
import { Lock, LockOpen } from 'lucide-react'
import {
  fileSize,
  readPrefs,
  targetSize,
  writePrefs,
  type Format,
  type Output,
  type Percent,
  type Quality,
  type SavePrefs,
} from './exportSettings'
import { t } from './strings'

const scales: [Percent, string, string][] = [
  [0, '原始', 'Original'],
  [100, '100%', '100%'],
  [125, '125%', '125%'],
  [150, '150%', '150%'],
  [175, '175%', '175%'],
  [200, '200%', '200%'],
]
const formats: Format[] = ['png', 'jpeg', 'webp', 'pdf']

type Props = {
  width: number
  height: number
  pixelScale: number
  measure: (output: Output) => Promise<number>
  confirm: (output: Output) => void
  close: () => void
}
export function SaveSheet({ width, height, pixelScale, measure, confirm, close }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [prefs, setPrefs] = useState<SavePrefs>(readPrefs)
  const [custom, setCustom] = useState(false)
  const [size, setSize] = useState(() => targetSize(width, height, readPrefs().scale, pixelScale))
  const [estimate, setEstimate] = useState('')
  function store(next: SavePrefs) {
    setPrefs(next)
    writePrefs(next)
  }
  const output: Output = {
    format: prefs.format,
    scale: custom ? 0 : prefs.scale,
    width: custom ? size[0] : 0,
    height: custom ? size[1] : 0,
    quality: prefs.quality,
    pixelScale,
  }
  useEffect(() => {
    dialog.current?.showModal()
  }, [])
  useEffect(() => {
    let current = true
    measure(output).then(
      (bytes) => current && setEstimate(fileSize(bytes)),
      () => current && setEstimate(''),
    )
    return () => {
      current = false
    }
  }, [output.format, output.scale, output.width, output.height, output.quality, output.pixelScale])
  function chooseScale(scale: Percent) {
    setCustom(false)
    setSize(targetSize(width, height, scale, pixelScale))
    store({ ...prefs, scale })
  }
  function editSize(index: 0 | 1, value: number) {
    const next = Math.round(value)
    if (!next) return
    const limit = index ? height : width
    const entered = Math.min(limit, Math.max(1, next))
    const other = index ? width : height
    const linked = Math.min(
      index ? width : height,
      Math.max(1, Math.round((entered * other) / limit)),
    )
    setCustom(true)
    setSize(index ? (prefs.lock ? [linked, entered] : [size[0], entered]) : prefs.lock ? [entered, linked] : [entered, size[1]])
  }
  return (
    <dialog
      ref={dialog}
      className="output-sheet"
      onClose={close}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
      onKeyDown={(e) => e.stopPropagation()}
    >
      <h2>{t('另存图片', 'Save image')}</h2>
      <p>{t('历史记录仍保存原始像素。', 'History keeps the original pixels.')}</p>
      <div className="output-label">{t('格式', 'Format')}</div>
      <div className="output-choices">
        {formats.map((format) => (
          <button
            key={format}
            aria-pressed={prefs.format === format}
            onClick={() => store({ ...prefs, format })}
          >
            {format === 'jpeg' ? 'JPEG' : format.toUpperCase()}
          </button>
        ))}
      </div>
      <div className="output-label">{t('保存缩放', 'Save scale')}</div>
      <div className="output-choices">
        {scales.map(([scale, cn, en]) => (
          <button
            key={scale}
            aria-pressed={!custom && prefs.scale === scale}
            onClick={() => chooseScale(scale)}
          >
            {t(cn, en)}
          </button>
        ))}
      </div>
      <div className="output-size">
        <input
          aria-label={t('宽度', 'Width')}
          type="number"
          min={1}
          max={width}
          value={size[0]}
          onChange={(e) => editSize(0, e.target.valueAsNumber)}
        />
        <span>×</span>
        <input
          aria-label={t('高度', 'Height')}
          type="number"
          min={1}
          max={height}
          value={size[1]}
          onChange={(e) => editSize(1, e.target.valueAsNumber)}
        />
        <button
          aria-pressed={prefs.lock}
          aria-label={t('锁定比例', 'Lock aspect ratio')}
          title={t('锁定比例', 'Lock aspect ratio')}
          onClick={() => store({ ...prefs, lock: !prefs.lock })}
        >
          {prefs.lock ? <Lock /> : <LockOpen />}
        </button>
      </div>
      {(prefs.format === 'jpeg' || prefs.format === 'pdf') && (
        <>
          <div className="output-label">{t('质量', 'Quality')}</div>
          <div className="output-choices">
            {([60, 80, 90] as Quality[]).map((quality) => (
              <button
                key={quality}
                aria-pressed={prefs.quality === quality}
                onClick={() => store({ ...prefs, quality })}
              >
                {quality}
              </button>
            ))}
          </div>
        </>
      )}
      <div className="output-label">{t('复制缩放', 'Copy scale')}</div>
      <div className="output-choices">
        {scales.map(([scale, cn, en]) => (
          <button
            key={scale}
            aria-pressed={prefs.copyScale === scale}
            onClick={() => store({ ...prefs, copyScale: scale })}
          >
            {t(cn, en)}
          </button>
        ))}
      </div>
      <p>{estimate ? t('预计 ', 'About ') + estimate : t('正在估算体积', 'Estimating size')}</p>
      <footer>
        <button onClick={close}>{t('取消', 'Cancel')}</button>
        <button className="primary" data-confirm-save onClick={() => confirm(output)}>
          {t('保存', 'Save')}
        </button>
      </footer>
    </dialog>
  )
}
