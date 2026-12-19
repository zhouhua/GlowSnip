import './style.css'
import { createRoot } from 'react-dom/client'
import { useEffect, useRef, useState } from 'react'
import { ArrowUpRight, CheckCircle2, Keyboard, Monitor, Pencil, SunMedium, X } from 'lucide-react'
import { native } from './native'
import { PermissionRow, usePermissionGuide } from '../packages/permission-guide/react'
import { defaultShortcut, labels, recordShortcut, storedShortcut } from './shortcut'
import { t, zh, mac, errorText } from './strings'
import { Library } from './Library'
import { Editor } from './Editor'
import { PinnedImage } from './PinnedImage'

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
  const [ocrPreview, setOcrPreview] = useState(localStorage.ocrPreview !== 'off')
  const [autostart, setAutostart] = useState(false)
  const [key, setKey] = useState(() =>
    storedShortcut(mac, localStorage.getItem('captureShortcut'), localStorage.hotkey),
  )
  const [registered, setRegistered] = useState(false)
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const error = failure ? errorText(failure) : ''
  const permission = usePermissionGuide(mac && native.available ? native.screenRecording : null)
  const permissionError = permission.failed ? errorText('settings') : ''
  const [changing, setChanging] = useState(false)
  const [pending, setPending] = useState(key)
  const [binding, setBinding] = useState(false)
  const [keyError, setKeyError] = useState('')
  const running = useRef(false)
  const dialog = useRef<HTMLDialogElement>(null)
  async function start(picker = false, intent = '') {
    if (running.current || !native.available || document.querySelector('dialog[open],.editor'))
      return
    running.current = true
    setBusy(true)
    setFailure(null)
    try {
      await native.start(localStorage.glow !== 'off', picker, intent)
    } catch (e) {
      if (e === 'permission' && mac) {
        await permission.open()
      } else if (e !== 'busy') setFailure(e)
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
    void native.autostartGet().then(setAutostart).catch(() => {})
  }, [])
  useEffect(() => {
    if (!native.available) return
    const sub = native.listen(
      () => void start(),
      () => void start(true),
      (e) => setFailure(e),
      (kind) => void start(false, kind),
    )
    sub.then(() => register(key)).catch((e) => setFailure(e))
    return () => {
      void sub.then((off) => off.forEach((f) => f()))
    }
  }, [])
  useEffect(() => {
    if (permission.status === 'granted' || permission.opening) {
      setFailure((previous: unknown) => (previous === 'permission' ? null : previous))
    }
  }, [permission.status, permission.opening])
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
    <Library
      start={() => void start()}
      pick={() => void start(true)}
      busy={busy}
      shortcut={<Keys value={key} />}
      openRecorder={openRecorder}
      warning={
        !native.available
          ? t('请使用 GlowSnip 桌面应用。', 'Open GlowSnip desktop.')
          : permissionError || error || (!changing && keyError) || ''
      }
      permission={
        <PermissionRow
          guide={permission}
          className="pref"
          locale={zh ? 'zh' : 'en'}
          label={t('屏幕录制权限', 'Screen recording')}
          icon={<Monitor size={18} />}
          actionIcon={<ArrowUpRight size={16} />}
        />
      }
      needsPermission={permission.status === 'required' || permission.status === 'guiding'}
      guiding={permission.status === 'guiding'}
      preferences={
        <>
          <div className="pref">
            <SunMedium size={18} />
            <span>{t('流光边框', 'Glow border')}</span>
            <button
              className="toggle"
              aria-label={t('流光边框', 'Glow border')}
              aria-pressed={glow}
              onClick={() => {
                localStorage.glow = glow ? 'off' : 'on'
                setGlow(!glow)
              }}
            >
              <i />
            </button>
          </div>
          <div className="pref">
            <span>{t('选区后预识别文字', 'Preview text after selection')}</span>
            <button
              className="toggle"
              aria-label={t('选区后预识别文字', 'Preview text after selection')}
              aria-pressed={ocrPreview}
              onClick={() => {
                localStorage.ocrPreview = ocrPreview ? 'off' : 'on'
                setOcrPreview(!ocrPreview)
              }}
            >
              <i />
            </button>
          </div>
          <div className="pref">
            <span>{t('开机启动', 'Launch at login')}</span>
            <button
              className="toggle"
              aria-label={t('开机启动', 'Launch at login')}
              aria-pressed={autostart}
              disabled={!native.available}
              onClick={() => {
                void native
                  .autostartSet(!autostart)
                  .then(setAutostart)
                  .catch((e) => setFailure(e))
              }}
            >
              <i />
            </button>
          </div>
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
        </>
      }
    >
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
    </Library>
  )
}
document.documentElement.lang = zh ? 'zh-CN' : 'en'
const query = new URLSearchParams(location.search)
const session = query.get('capture'),
  pin = query.get('pin')
createRoot(document.getElementById('root')!).render(
  pin ? <PinnedImage id={Number(pin)} /> : session ? <Editor id={Number(session)} /> : <Home />,
)
