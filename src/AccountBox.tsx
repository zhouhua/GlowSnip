import { useEffect, useState } from 'react'
import { native } from './native'
import { t, errorText } from './strings'

export type AccountStatus = {
  logged_in: boolean
  email: string
  origin: string
  purchased: number
  daily: number
  goodwill: number
  ask_cost: number
  translate_cost: number
}

export function creditsOf(status: AccountStatus) {
  return status.purchased + status.daily + status.goodwill
}

export function officialUrl(url: string, origin: string) {
  return Boolean(origin) && (url === origin || url.startsWith(origin + '/'))
}

function sourceLabel(app?: string | null) {
  if (app === 'inkara') return 'Inkara'
  if (app === 'glowsnip') return t('流光截图', 'GlowSnip')
  return ''
}

export function AccountBox({ compact = false }: { compact?: boolean }) {
  const [status, setStatus] = useState<AccountStatus>()
  const [email, setEmail] = useState('')
  const [code, setCode] = useState('')
  const [catalog, setCatalog] = useState<
    { sku: string; kind: string; price_fen: number; credits: number; months: number }[]
  >([])
  const [ledger, setLedger] = useState<{
    entries: { id: string; delta: number; reason: string; app?: string | null; created_at: string }[]
    orders: { id: string; sku: string; amount_fen: number; status: string; created_at: string }[]
  }>({ entries: [], orders: [] })
  const [note, setNote] = useState('')
  const [busy, setBusy] = useState(false)

  async function refresh() {
    if (!native.available) return
    const next = await native.accountStatus()
    setStatus(next)
    if (!compact) {
      setCatalog(await native.accountCatalog().catch(() => []))
      if (next.logged_in) setLedger(await native.accountLedger().catch(() => ({ entries: [], orders: [] })))
    }
  }

  useEffect(() => {
    void refresh().catch((e) => {
      if (String(e) !== 'denied') setNote(errorText(e))
    })
  }, [])

  async function send() {
    setBusy(true)
    setNote('')
    try {
      await native.accountEmail(email)
      setNote(t('验证码已发送到邮箱', 'Verification code sent to the email'))
    } catch (e) {
      setNote(errorText(e))
    } finally {
      setBusy(false)
    }
  }

  async function login() {
    setBusy(true)
    setNote('')
    try {
      await native.accountLogin(email, code)
      setCode('')
      await refresh()
    } catch (e) {
      setNote(errorText(e))
    } finally {
      setBusy(false)
    }
  }

  async function buy(sku: string) {
    setBusy(true)
    setNote('')
    try {
      const url = await native.accountCheckout(sku)
      await native.openLink(url)
    } catch (e) {
      setNote(errorText(e))
    } finally {
      setBusy(false)
    }
  }

  if (!native.available) return null

  return (
    <div className={compact ? 'account-box compact' : 'account-box'}>
      {status?.logged_in ? (
        <>
          <p>
            {t('已登录', 'Signed in')} {status.email || ''}
            {' · '}
            {t('积分', 'Credits')} {creditsOf(status)}
            {t(
              `（购买 ${status.purchased}，今日 ${status.daily}，赠送 ${status.goodwill}）`,
              ` (purchased ${status.purchased}, today ${status.daily}, gift ${status.goodwill})`,
            )}
          </p>
          <button
            disabled={busy}
            onClick={() => {
              void native
                .accountLogout()
                .then(setStatus)
                .catch((e) => setNote(errorText(e)))
            }}
          >
            {t('退出登录', 'Sign out')}
          </button>
        </>
      ) : (
        <>
          <p>
            {t(
              '官方翻译和官方 AI 使用账号积分。第一次真正发送时才需要登录。普通截图和自备服务不需要登录。',
              'Official translation and official AI use account credits. Sign in only when you first send. Ordinary capture and your own service do not need an account.',
            )}
          </p>
          <label>
            {t('邮箱', 'Email')}
            <input
              value={email}
              aria-label={t('邮箱', 'Email')}
              autoComplete="email"
              onChange={(e) => setEmail(e.target.value)}
            />
          </label>
          <label>
            {t('验证码', 'Code')}
            <input
              value={code}
              aria-label={t('验证码', 'Code')}
              inputMode="numeric"
              onChange={(e) => setCode(e.target.value)}
            />
          </label>
          <div className="ai-presets">
            <button disabled={busy || !email.trim()} onClick={() => void send()}>
              {t('发送验证码', 'Send code')}
            </button>
            <button disabled={busy || !email.trim() || code.trim().length !== 6} onClick={() => void login()}>
              {t('登录', 'Sign in')}
            </button>
          </div>
        </>
      )}
      {!compact && catalog.length > 0 && (
        <div className="ai-presets">
          {catalog.map((item) => (
            <button key={item.sku} disabled={busy || !status?.logged_in} onClick={() => void buy(item.sku)}>
              {item.kind === 'pack'
                ? t(`${item.credits} 积分 ¥${(item.price_fen / 100).toFixed(2)}`, `${item.credits} credits ¥${(item.price_fen / 100).toFixed(2)}`)
                : t(
                    `${item.months} 个月会员 ¥${(item.price_fen / 100).toFixed(2)}`,
                    `${item.months} month membership ¥${(item.price_fen / 100).toFixed(2)}`,
                  )}
            </button>
          ))}
        </div>
      )}
      {!compact && status?.logged_in && (ledger.entries.length > 0 || ledger.orders.length > 0) && (
        <div>
          <small>{t('最近明细', 'Recent activity')}</small>
          {ledger.orders.slice(0, 5).map((order) => (
            <small key={order.id}>
              {order.created_at} · {order.sku} · ¥{(order.amount_fen / 100).toFixed(2)} · {order.status}
            </small>
          ))}
          {ledger.entries.slice(0, 8).map((entry) => {
            const source = sourceLabel(entry.app)
            return (
              <small key={entry.id}>
                {entry.created_at} · {entry.delta > 0 ? '+' : ''}
                {entry.delta} · {entry.reason}
                {source ? ` · ${source}` : ''}
              </small>
            )
          })}
        </div>
      )}
      {note && <small>{note}</small>}
    </div>
  )
}
