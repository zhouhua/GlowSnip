import { createRoot } from 'react-dom/client'
import { useEffect, useRef, useState } from 'react'
import { Scan, Grid2X2, Image, ChevronDown, SunMedium, Check } from 'lucide-react'
import { native, type Source } from './native'
import { t, zh, mac, mod, errorText } from './strings'
import { Editor } from './Editor'
import './style.css'

function Home() {
  const [glow, setGlow] = useState(localStorage.glow !== 'off')
  const [key, setKey] = useState(localStorage.hotkey || 'A')
  const [registered, setRegistered] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const running = useRef(false)
  async function start(source: Source) {
    if (running.current || !native.available) return
    running.current = true
    setBusy(true)
    setError('')
    try {
      await native.start(source, localStorage.glow !== 'off')
    } catch (e) {
      if (e !== 'busy') setError(errorText(e))
    } finally {
      running.current = false
      setBusy(false)
    }
  }
  async function register(k: string) {
    setError('')
    try {
      await native.hotkey(k)
      setKey(k)
      setRegistered(true)
      localStorage.hotkey = k
    } catch (e) {
      setError(errorText(e))
    }
  }
  useEffect(() => {
    if (!native.available) return
    const sub = native.listen(
      () => void start('screen'),
      (e) => setError(errorText(e)),
    )
    sub.then(() => register(key)).catch((e) => setError(errorText(e)))
    return () => {
      void sub.then((off) => off.forEach((f) => f()))
    }
  }, [])
  return (
    <main className="home">
      <header>
        <img width="36" height="36" src="/mark.svg" alt="" />
        <strong>GlowSnip</strong>
        <span>{t('流光截图', 'Screen capture')}</span>
        <button
          className="toggle"
          aria-pressed={glow}
          onClick={() => {
            localStorage.glow = glow ? 'off' : 'on'
            setGlow(!glow)
          }}
        >
          <SunMedium size={16} />
          {t('流光边框', 'Glow border')}
          <i />
        </button>
      </header>
      <section className="mountain">
        <div className={'spot ' + (glow ? 'glow' : 'plain')}>
          <span className="tag">{t('选区预览', 'Selection preview')}</span>
          <div className="light" />
          <Handles />
        </div>
      </section>
      <div className="actions">
        <div>
          <h1>{t('捕捉所见，传达所想。', 'Capture what you see.')}</h1>
          <p>
            {t(
              '在鼠标所在屏幕框选或点击窗口，回车即可复制。',
              'Select a region or window, then press Enter to copy.',
            )}
          </p>
        </div>
        <button
          disabled={!native.available || busy}
          className="primary"
          onClick={() => start('screen')}
        >
          <Scan size={19} />
          {busy ? t('正在准备…', 'Preparing…') : t('开始截图', 'Capture')}
        </button>
      </div>
      <div className="bottom">
        <div className="combo">
          {registered ? <Check size={15} /> : null}
          {t('截图快捷键', 'Shortcut')}
          <label>
            {mod} {mac ? '⇧' : 'Shift'} {key}
            <ChevronDown size={13} />
            <select
              disabled={!native.available}
              value={key}
              onChange={(e) => register(e.target.value)}
              aria-label={t('修改快捷键', 'Change shortcut')}
            >
              {['A', 'S', 'G', 'X'].map((k) => (
                <option key={k} value={k}>
                  {mod} + Shift + {k}
                </option>
              ))}
            </select>
          </label>
        </div>
        <button disabled={!native.available || busy} onClick={() => start('sample')}>
          <Image size={16} />
          {t('样图练习', 'Practice')}
        </button>
        <button disabled={!native.available || busy} onClick={() => start('grid')}>
          <Grid2X2 size={16} />
          {t('像素校验', 'Pixel grid')}
        </button>
      </div>
      <div role="status" className="message">
        {native.available
          ? error
          : t(
              '截图功能请在 GlowSnip 桌面应用中使用。',
              'Open the GlowSnip desktop app to capture.',
            )}
      </div>
    </main>
  )
}
function Handles() {
  return (
    <>
      {['nw', 'ne', 'se', 'sw', 'n', 's', 'e', 'w'].map((h) => (
        <i className={'grip ' + h} key={h} />
      ))}
    </>
  )
}
document.documentElement.lang = zh ? 'zh-CN' : 'en'
const session = new URLSearchParams(location.search).get('capture')
createRoot(document.getElementById('root')!).render(
  session ? <Editor id={Number(session)} /> : <Home />,
)
