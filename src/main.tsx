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
import { RecordInk } from './RecordInk'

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
  const [welcomeLaunch, setWelcomeLaunch] = useState(true)
  const [key, setKey] = useState(() =>
    storedShortcut(mac, localStorage.getItem('captureShortcut'), localStorage.hotkey),
  )
  const [locale, setLocale] = useState(localStorage.locale || 'auto')
  const [extras, setExtras] = useState({
    record: localStorage.recordShortcut || '',
    ocr: localStorage.ocrShortcut || '',
    translate: localStorage.translateShortcut || '',
    picker: localStorage.pickerShortcut || '',
    delay: localStorage.delayShortcut || '',
  })
  const [editKind, setEditKind] = useState<
    'capture' | 'record' | 'ocr' | 'translate' | 'picker' | 'delay'
  >('capture')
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
  const [keyFails, setKeyFails] = useState<string[]>([])
  const [welcome, setWelcome] = useState(() => localStorage.welcomed !== '1')
  const [feed, setFeed] = useState('')
  const [autoUpdate, setAutoUpdate] = useState(true)
  const [updateNote, setUpdateNote] = useState('')
  const [updateUrl, setUpdateUrl] = useState('')
  const [latest, setLatest] = useState('')
  const [mcpOn, setMcpOn] = useState(false)
  const [mcpPort, setMcpPort] = useState(17321)
  const [mcpToken, setMcpToken] = useState('')
  const [mcpRunning, setMcpRunning] = useState(false)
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
    void native
      .updateConfig()
      .then((status) => {
        setFeed(status.feed)
        setAutoUpdate(status.auto)
      })
      .catch(() => {})
    void native
      .mcpConfig()
      .then((status) => {
        setMcpOn(status.enabled)
        setMcpPort(status.port)
        setMcpToken(status.token)
        setMcpRunning(status.running)
      })
      .catch(() => {})
    const updates = native.onUpdate((status) => {
      if (!status.newer) return
      setLatest(status.latest)
      setUpdateUrl(status.url)
      setUpdateNote(
        t(`发现新版本 ${status.latest}`, `Version ${status.latest} is available`),
      )
    })
    return () => {
      void updates.then((off) => off())
    }
  }, [])
  useEffect(() => {
    if (!native.available) return
    const sub = native.listen(
      () => void start(),
      () => void start(true),
      (e) => setFailure(e),
      (kind) => void start(false, kind),
    )
    sub
      .then(() => register(key))
      .then(async () => {
        const labels = {
          record: t('录屏快捷键', 'Record shortcut'),
          ocr: t('识别快捷键', 'Recognize shortcut'),
          translate: t('翻译快捷键', 'Translate shortcut'),
          picker: t('取色快捷键', 'Color picker shortcut'),
          delay: t('延时快捷键', 'Delayed capture shortcut'),
        }
        const failed: string[] = []
        for (const kind of ['record', 'ocr', 'translate', 'picker', 'delay'] as const) {
          if (!extras[kind]) continue
          try {
            await native.extraHotkey(kind, extras[kind])
          } catch {
            failed.push(labels[kind])
          }
        }
        setKeyFails(failed)
      })
      .catch((e) => setFailure(e))
    return () => {
      void sub.then((off) => off.forEach((f) => f()))
    }
  }, [])
  useEffect(() => {
    if (permission.status === 'granted' || permission.opening) {
      setFailure((previous: unknown) => (previous === 'permission' ? null : previous))
    }
  }, [permission.status, permission.opening])
  function openRecorder(
    kind: 'capture' | 'record' | 'ocr' | 'translate' | 'picker' | 'delay' = 'capture',
  ) {
    setEditKind(kind)
    setPending(kind === 'capture' ? key : extras[kind])
    setKeyError('')
    setChanging(true)
    dialog.current?.showModal()
  }
  async function saveExtra(
    kind: 'record' | 'ocr' | 'translate' | 'picker' | 'delay',
    value: string,
  ) {
    setBinding(true)
    setKeyError('')
    try {
      await native.extraHotkey(kind, value)
      setExtras((prev) => ({ ...prev, [kind]: value }))
      localStorage[kind + 'Shortcut'] = value
      dialog.current?.close()
    } catch (e) {
      setKeyError(errorText(e))
    } finally {
      setBinding(false)
    }
  }
  function choose(value: string) {
    setPending(value)
    setKeyError('')
  }
  return (
    <>
    {welcome && native.available && (
      <div className="welcome" role="dialog" aria-label={t('欢迎使用 GlowSnip', 'Welcome to GlowSnip')}>
        <div className="welcome-card">
          <div className="welcome-glow" />
          <h1>{t('欢迎使用 GlowSnip', 'Welcome to GlowSnip')}</h1>
          <p>
            {t(
              '按下截图快捷键即可冻结画面。普通截图不需要登录，也不会上传。',
              'Press the capture shortcut to freeze the screen. Ordinary capture needs no account and does not upload.',
            )}
          </p>
          <p>
            {t('当前截图键', 'Capture shortcut')} <Keys value={key} />
          </p>
          {permission.status === 'required' || permission.status === 'guiding' ? (
            <p>{t('还需要允许屏幕录制。', 'Screen recording permission is still required.')}</p>
          ) : (
            <p>{t('屏幕录制已允许。', 'Screen recording is allowed.')}</p>
          )}
          <label>
            <input
              type="checkbox"
              checked={welcomeLaunch}
              onChange={() => setWelcomeLaunch((value) => !value)}
            />
            {t('开机启动', 'Launch at login')}
          </label>
          <button
            type="button"
            className="primary"
            onClick={() => {
              localStorage.welcomed = '1'
              setWelcome(false)
              if (welcomeLaunch !== autostart) {
                void native
                  .autostartSet(welcomeLaunch)
                  .then(setAutostart)
                  .catch((e) => setFailure(e))
              }
            }}
          >
            {t('开始使用', 'Get started')}
          </button>
        </div>
      </div>
    )}
    <Library
      start={() => void start()}
      pick={() => void start(true)}
      busy={busy}
      shortcut={<Keys value={key} />}
      openRecorder={openRecorder}
      warning={
        !native.available
          ? t('请使用 GlowSnip 桌面应用。', 'Open GlowSnip desktop.')
          : permissionError ||
            error ||
            (!changing && keyError) ||
            (keyFails.length
              ? t('这些快捷键未能注册：', 'These shortcuts could not be registered: ') +
                keyFails.join(zh ? '、' : ', ')
              : '') ||
            ''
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
              onClick={() => openRecorder('capture')}
              aria-label={t('修改截图快捷键', 'Edit shortcut')}
            >
              <Keys value={key} />
              <Pencil size={14} />
            </button>
          </div>
          {(
            [
              ['record', t('录屏快捷键', 'Record shortcut')],
              ['ocr', t('识别快捷键', 'Recognize shortcut')],
              ['translate', t('翻译快捷键', 'Translate shortcut')],
              ['picker', t('取色快捷键', 'Color picker shortcut')],
              ['delay', t('延时快捷键', 'Delayed capture shortcut')],
            ] as const
          ).map(([kind, label]) => (
            <div className="pref" key={kind}>
              <span>{label}</span>
              <button
                className="edit-key"
                disabled={!native.available || binding}
                onClick={() => openRecorder(kind)}
                aria-label={label}
              >
                <Keys value={extras[kind]} />
                <Pencil size={14} />
              </button>
            </div>
          ))}
          <div className="pref">
            <span>{t('界面语言', 'Language')}</span>
            <select
              value={locale}
              aria-label={t('界面语言', 'Language')}
              onChange={(e) => {
                const next = e.target.value
                localStorage.locale = next
                setLocale(next)
                location.reload()
              }}
            >
              <option value="auto">{t('跟随系统', 'Follow system')}</option>
              <option value="zh">简体中文</option>
              <option value="en">English</option>
            </select>
          </div>
          <div className="pref pref-stack">
            <span>{t('检查更新', 'Check for updates')}</span>
            <button
              className="toggle"
              aria-label={t('自动检查更新', 'Check for updates automatically')}
              aria-pressed={autoUpdate}
              disabled={!native.available}
              onClick={() => {
                const next = !autoUpdate
                setAutoUpdate(next)
                void native.updateSave(feed, next).catch((e) => setFailure(e))
              }}
            >
              <i />
            </button>
            <input
              value={feed}
              aria-label={t('更新地址', 'Update feed')}
              placeholder={t('GitHub 仓库或 https JSON 地址', 'GitHub repo or https JSON URL')}
              onChange={(e) => setFeed(e.target.value)}
              onBlur={() => {
                if (!native.available) return
                void native.updateSave(feed, autoUpdate).catch((e) => setFailure(e))
              }}
            />
            <button
              disabled={!native.available}
              onClick={() => {
                void native
                  .updateSave(feed, autoUpdate)
                  .then(() => native.updateCheck())
                  .then((status) => {
                    setLatest(status.latest)
                    setUpdateUrl(status.url)
                    setUpdateNote(
                      status.newer
                        ? t(`发现新版本 ${status.latest}`, `Version ${status.latest} is available`)
                        : t('已是当前发布的最新版本。', 'This is the latest published version.'),
                    )
                  })
                  .catch((e) => setFailure(e))
              }}
            >
              {t('立即检查', 'Check now')}
            </button>
            {updateNote && <small>{updateNote}</small>}
            {updateUrl && latest && (
              <>
                <button
                  onClick={() => {
                    void native.openLink(updateUrl).catch((e) => setFailure(e))
                  }}
                >
                  {t('打开发布页', 'Open release page')}
                </button>
                <button
                  onClick={() => {
                    void native
                      .updateSkip(latest)
                      .then(() => {
                        setUpdateNote('')
                        setUpdateUrl('')
                      })
                      .catch((e) => setFailure(e))
                  }}
                >
                  {t('跳过此版本', 'Skip this version')}
                </button>
              </>
            )}
          </div>
          <div className="pref pref-stack">
            <span>{t('本地插件接口', 'Local plugin interface')}</span>
            <button
              className="toggle"
              aria-label={t('本地插件接口', 'Local plugin interface')}
              aria-pressed={mcpOn}
              disabled={!native.available}
              onClick={() => {
                const next = !mcpOn
                void native
                  .mcpSave(next, mcpPort)
                  .then((status) => {
                    setMcpOn(status.enabled)
                    setMcpRunning(status.running)
                    setMcpToken(status.token)
                    setMcpPort(status.port)
                  })
                  .catch((e) => setFailure(e))
              }}
            >
              <i />
            </button>
            <input
              type="number"
              min={1024}
              max={65535}
              value={mcpPort}
              aria-label={t('插件端口', 'Plugin port')}
              onChange={(e) => setMcpPort(Number(e.target.value) || 17321)}
              onBlur={() => {
                if (!native.available || !mcpOn) return
                void native
                  .mcpSave(true, mcpPort)
                  .then((status) => setMcpRunning(status.running))
                  .catch((e) => setFailure(e))
              }}
            />
            <small>
              {mcpRunning
                ? t('仅本机 127.0.0.1 可连接，只读已遮挡历史。', 'Only 127.0.0.1 can connect. Read-only redacted history.')
                : t('默认关闭。打开后可供本机 MCP 客户端读取已遮挡历史。', 'Off by default. When on, a local MCP client can read redacted history.')}
            </small>
            {mcpToken && (
              <button
                onClick={() => {
                  void native.copyText(mcpToken).catch((e) => setFailure(e))
                }}
              >
                {t('复制令牌', 'Copy token')}
              </button>
            )}
            <button
              disabled={!native.available}
              onClick={() => {
                void native
                  .mcpRotate()
                  .then((status) => setMcpToken(status.token))
                  .catch((e) => setFailure(e))
              }}
            >
              {t('更换令牌', 'Rotate token')}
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
          <h2 id="shortcut-title">
            {editKind === 'capture'
              ? t('截图快捷键', 'Capture shortcut')
              : editKind === 'record'
                ? t('录屏快捷键', 'Record shortcut')
                : editKind === 'ocr'
                  ? t('识别快捷键', 'Recognize shortcut')
                  : editKind === 'translate'
                    ? t('翻译快捷键', 'Translate shortcut')
                    : editKind === 'picker'
                      ? t('取色快捷键', 'Color picker shortcut')
                      : t('延时快捷键', 'Delayed capture shortcut')}
          </h2>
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
          <button
            className="primary"
            disabled={binding}
            onClick={() => (editKind === 'capture' ? register(pending) : void saveExtra(editKind, pending))}
          >
            {t('保存', 'Save')}
          </button>
        </footer>
      </dialog>
    </Library>
    </>
  )
}
document.documentElement.lang = zh ? 'zh-CN' : 'en'
const query = new URLSearchParams(location.search)
const session = query.get('capture'),
  pin = query.get('pin'),
  ink = query.get('ink')
createRoot(document.getElementById('root')!).render(
  ink ? (
    <RecordInk width={Number(query.get('w')) || 1} height={Number(query.get('h')) || 1} />
  ) : pin ? (
    <PinnedImage id={Number(pin)} />
  ) : session ? (
    <Editor id={Number(session)} />
  ) : (
    <Home />
  ),
)
