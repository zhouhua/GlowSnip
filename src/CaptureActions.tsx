import { useEffect, useRef, useState } from 'react'
import { Pipette, Timer, Palette, Star, Trash2, X } from 'lucide-react'
import { native, type Catalog } from './native'
import { colorText, formats } from './colors'
import { t, errorText } from './strings'

export function CaptureActions({
  colors = [],
  busy,
  start,
  pick,
}: {
  colors: Catalog['colors']
  busy: boolean
  start: () => void
  pick: () => void
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [palette, setPalette] = useState(false),
    [deadline, setDeadline] = useState(0),
    [seconds, setSeconds] = useState(0)
  const [mode, setMode] = useState(0),
    [notice, setNotice] = useState('')
  function open(showColors: boolean) {
    if (document.querySelector('dialog[open],.editor')) return
    setPalette(showColors)
    setNotice('')
    dialog.current?.showModal()
  }
  useEffect(() => {
    if (!native.available) return
    const sub = native.onDelay(() => open(false))
    return () => {
      void sub.then((off) => off())
    }
  }, [])
  useEffect(() => {
    if (!deadline) return
    const timer = setInterval(() => {
      const left = Math.ceil((deadline - Date.now()) / 1000)
      if (left > 0) setSeconds(left)
      else if (dialog.current?.open) {
        clearInterval(timer)
        dialog.current.close()
        setDeadline(0)
        start()
      }
    }, 100)
    return () => clearInterval(timer)
  }, [deadline])
  const picker = t('独立取色', 'Color picker'),
    delay = t('延时截图', 'Delayed capture'),
    history = t('取色历史与收藏', 'Colors and favorites'),
    cancel = t('取消', 'Cancel')
  async function change(c: number, action: string) {
    try {
      await native.palette(c, mode, action)
      setNotice(action === 'copy' ? t('已复制', 'Copied') : '')
    } catch (e) {
      setNotice(errorText(e))
    }
  }
  return (
    <>
      <div className="quick-tools">
        <button title={picker} disabled={busy || !native.available} onClick={pick}>
          <Pipette />
        </button>
        <button title={delay} disabled={busy || !native.available} onClick={() => open(false)}>
          <Timer />
        </button>
        <button title={history} onClick={() => open(true)}>
          <Palette />
        </button>
      </div>
      <dialog className="capture-options" ref={dialog} onClose={() => setDeadline(0)}>
        <header>
          <h2>{palette ? history : delay}</h2>
          <button title={cancel} onClick={() => dialog.current?.close()}>
            <X />
          </button>
        </header>
        {palette ? (
          <>
            <div className="quick-tools">
              {formats.map((f, i) => (
                <button key={f} aria-pressed={mode === i} onClick={() => setMode(i)}>
                  {f}
                </button>
              ))}
            </div>
            <small role="status">
              {notice || t('点击色值复制 · 收藏置顶', 'Click to copy · Favorites first')}
            </small>
            {!colors.length && <p>{t('暂无取色记录', 'No colors yet')}</p>}
            {[...colors]
              .sort((a, b) => Number(b[1]) - Number(a[1]))
              .map(([c, fav]) => (
                <div className="color-row" key={c}>
                  <button onClick={() => change(c, 'copy')}>
                    <i style={{ background: colorText(c, 0) }} />
                    {colorText(c, mode)}
                  </button>
                  <button
                    title={fav ? t('取消收藏', 'Unfavorite') : t('收藏', 'Favorite')}
                    onClick={() => change(c, 'star')}
                  >
                    <Star fill={fav ? 'currentColor' : 'none'} />
                  </button>
                  {!fav && (
                    <button title={t('删除', 'Delete')} onClick={() => change(c, 'remove')}>
                      <Trash2 />
                    </button>
                  )}
                </div>
              ))}
          </>
        ) : deadline ? (
          <footer>
            <strong>{seconds} s</strong>
            <button onClick={() => dialog.current?.close()}>{cancel} · Esc</button>
          </footer>
        ) : (
          <div className="quick-tools">
            {[3, 5, 10].map((n) => (
              <button
                key={n}
                onClick={() => {
                  setSeconds(n)
                  setDeadline(Date.now() + 1000 * n)
                }}
              >
                {n} s
              </button>
            ))}
          </div>
        )}
      </dialog>
    </>
  )
}
