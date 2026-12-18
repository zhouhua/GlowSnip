import { createRoot } from 'react-dom/client'
import { useEffect, useRef, useState } from 'react'
import {
  ArrowUpRight,
  CheckCircle2,
  Keyboard,
  Monitor,
  Pencil,
  Scan,
  SunMedium,
  X,
} from 'lucide-react'
import { native } from './native'
import { defaultShortcut, labels, recordShortcut, storedShortcut } from './shortcut'
import { t, zh, mac, errorText } from './strings'
import { Editor } from './Editor'
import './style.css'

function Keys({ value }: { value: string }) {
  return value ? (
    <span className="keys">
      {labels(value, mac).map((s, i) => (
        <kbd key={i}>{s}</kbd>
      ))}
    </span>
  ) : (
    <span>{t('未设置', 'Off')}</span>
  )
}

function Home() {
  const [glow, setGlow] = useState(localStorage.glow !== 'off')
  const [key, setKey] = useState(() =>
    storedShortcut(mac, localStorage.getItem('captureShortcut'), localStorage.hotkey),
  )
  const [registered, setRegistered] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [allowed, setAllowed] = useState<boolean | null>(null)
  const [guiding, setGuiding] = useState(false)
  const [changing, setChanging] = useState(false)
  const [pending, setPending] = useState(key)
  const [binding, setBinding] = useState(false)
  const [keyError, setKeyError] = useState('')
  const running = useRef(false)
  const dialog = useRef<HTMLDialogElement>(null)
  async function start() {
    if (running.current || !native.available || dialog.current?.open) return
    running.current = true
    setBusy(true)
    setError('')
    try {
      await native.start(localStorage.glow !== 'off')
    } catch (e) {
      if (e === 'permission') setAllowed(false)
      if (e !== 'busy') setError(errorText(e))
    } finally {
      running.current = false
      setBusy(false)
    }
  }
  async function register(k: string) {
    setBinding(true)
    setKeyError('')
    try {
      await native.hotkey(k)
      setKey(k)
      setRegistered(!!k)
      localStorage.captureShortcut = k
      dialog.current?.close()
    } catch (e) {
      setKeyError(errorText(e))
    } finally {
      setBinding(false)
    }
  }
  useEffect(() => {
    if (!native.available) return
    const sub = native.listen(
      () => void start(),
      (e) => setError(errorText(e)),
    )
    sub.then(() => register(key)).catch((e) => setError(errorText(e)))
    return () => {
      void sub.then((off) => off.forEach((f) => f()))
    }
  }, [])
  useEffect(() => {
    if (!native.available || !mac) return
    let active = true
    const refresh = () =>
      native
        .permission()
        .then((value) => {
          if (!active) return
          setAllowed(value)
          if (value) {
            setGuiding(false)
            setError('')
          }
        })
        .catch(() => {
          if (active) setAllowed(null)
        })
    void refresh()
    window.addEventListener('focus', refresh)
    const timer = guiding ? window.setInterval(refresh, 1500) : undefined
    const limit = guiding ? window.setTimeout(() => setGuiding(false), 180000) : undefined
    return () => {
      active = false
      window.removeEventListener('focus', refresh)
      clearInterval(timer)
      clearTimeout(limit)
    }
  }, [guiding])
  async function guide() {
    setError('')
    try {
      await native.guide()
      setGuiding(true)
    } catch (e) {
      setError(errorText(e))
    }
  }
  function openRecorder() {
    setPending(key)
    setKeyError('')
    setChanging(true)
    dialog.current?.showModal()
  }
  function choose(value: string) {
    setPending(value)
    setKeyError('')
  }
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
        <button disabled={!native.available || busy} className="primary" onClick={start}>
          <Scan size={19} />
          {busy ? t('正在准备…', 'Preparing…') : t('开始截图', 'Capture')}
        </button>
      </div>
      <div className="prefs">
        <div className="pref">
          <Keyboard size={18} />
          <span>{t('截图快捷键', 'Shortcut')}</span>
          {registered && <CheckCircle2 className="ok" size={14} />}
          <button
            className="edit-key"
            disabled={!native.available || binding}
            onClick={openRecorder}
            aria-label={t('修改截图快捷键', 'Edit shortcut')}
          >
            <Keys value={key} />
            <Pencil size={14} />
          </button>
        </div>
        {mac && (
          <div className="pref">
            <Monitor size={18} />
            <span>{t('屏幕录制权限', 'Screen recording')}</span>
            <small className={allowed ? 'ok' : ''}>
              {allowed
                ? t('已授权', 'Allowed')
                : allowed === false
                  ? t('待授权', 'Required')
                  : t('待检测', 'Unknown')}
            </small>
            <button className="guide" onClick={guide} disabled={!native.available}>
              {allowed ? t('管理权限', 'Manage') : t('去授权', 'Grant access')}
              <ArrowUpRight size={16} />
            </button>
          </div>
        )}
      </div>
      <div
        role="status"
        className={'message' + (error || (!changing && keyError) ? ' failure' : '')}
      >
        {!native.available
          ? t('请使用 GlowSnip 桌面应用。', 'Open GlowSnip desktop.')
          : error ||
            (!changing && keyError) ||
            (guiding && !allowed
              ? t(
                  '将悬浮条中的应用拖入列表并打开开关。若已开启仍未生效，请退出并重新打开 GlowSnip。',
                  'Drag the app into the list and turn it on. Restart GlowSnip if needed.',
                )
              : t(
                  mac
                    ? '关闭窗口后，点击程序坞图标或从菜单栏重新打开。'
                    : '关闭窗口后，点击任务栏图标或从托盘重新打开。',
                  mac
                    ? 'Reopen this window from the Dock or menu bar.'
                    : 'Reopen this window from the taskbar or system tray.',
                ))}
      </div>
      <dialog
        ref={dialog}
        aria-labelledby="shortcut-title"
        onClose={() => {
          setChanging(false)
          if (registered || !key) setKeyError('')
        }}
        onCancel={(e) => {
          if (binding) e.preventDefault()
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape' && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) return
          if (e.key === 'Tab' && !e.ctrlKey && !e.metaKey && !e.altKey) return
          if (
            (e.key === 'Enter' || e.key === ' ') &&
            e.target instanceof HTMLButtonElement &&
            !e.ctrlKey &&
            !e.metaKey &&
            !e.altKey &&
            !e.shiftKey
          )
            return
          e.preventDefault()
          if (binding) return
          const value = recordShortcut(e.nativeEvent)
          if (value) choose(value)
        }}
      >
        <header>
          <h2 id="shortcut-title">{t('截图快捷键', 'Capture shortcut')}</h2>
          <button
            disabled={binding}
            aria-label={t('取消', 'Cancel')}
            onClick={() => dialog.current?.close()}
          >
            <X size={17} />
          </button>
        </header>
        <p>
          {t(
            '直接按下新的组合键，或使用下面的建议。',
            'Press a new combination or try a suggestion.',
          )}
        </p>
        <div className="recorder" tabIndex={0} autoFocus>
          <Keys value={pending} />
        </div>
        <div className="suggestions">
          {[defaultShortcut(mac), mac ? 'Control+Alt+KeyS' : 'Alt+KeyS', 'F1'].map((value) => (
            <button key={value} onClick={() => choose(value)}>
              <Keys value={value} />
            </button>
          ))}
        </div>
        <div role="alert">
          {keyError ||
            (pending && !pending.includes('+') && !/^F\d+$/.test(pending)
              ? t(
                  '单键会影响其他应用的正常输入，请谨慎保存。',
                  'A single key can interfere with normal typing.',
                )
              : '')}
        </div>
        <footer>
          <button disabled={binding} onClick={() => choose('')}>
            {t('清除快捷键', 'Clear shortcut')}
          </button>
          <button disabled={binding} onClick={() => dialog.current?.close()}>
            {t('取消', 'Cancel')}
          </button>
          <button className="primary" disabled={binding} onClick={() => register(pending)}>
            {t('保存', 'Save')}
          </button>
        </footer>
      </dialog>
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
