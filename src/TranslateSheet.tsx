import { useEffect, useState } from 'react'
import { t } from './strings'
import { AccountBox, creditsOf, officialUrl, type AccountStatus } from './AccountBox'
import { native } from './native'

const languages = [
  ['auto', '自动', 'Auto'],
  ['zh', '中文', 'Chinese'],
  ['en', '英语', 'English'],
  ['ja', '日语', 'Japanese'],
  ['ko', '韩语', 'Korean'],
  ['fr', '法语', 'French'],
  ['de', '德语', 'German'],
  ['es', '西班牙语', 'Spanish'],
] as const

type Profile = { id: string; name: string; url: string; has_key: boolean }
type Props = {
  url: string
  sourceLang: string
  targetLang: string
  keySet: boolean
  apiKey: string
  sourceText: string
  translated: string
  bilingual: boolean
  busy: boolean
  ready: boolean
  profiles: Profile[]
  active: string
  setUrl: (url: string) => void
  setSourceLang: (lang: string) => void
  setTargetLang: (lang: string) => void
  setApiKey: (key: string) => void
  setBilingual: (on: boolean) => void
  select: (id: string) => void
  add: () => void
  remove: () => void
  save: () => void
  run: () => void
  copy: () => void
  saveBitmap: () => void
  pinBitmap: () => void
  close: () => void
  confirm?: boolean
  accept?: () => void
  origin?: string
}

function Language({
  value,
  allowAuto,
  change,
  label,
}: {
  value: string
  allowAuto: boolean
  change: (lang: string) => void
  label: string
}) {
  return (
    <label>
      {label}
      <select value={value} aria-label={label} onChange={(e) => change(e.target.value)}>
        {languages
          .filter(([code]) => allowAuto || code !== 'auto')
          .map(([code, zh, en]) => (
            <option key={code} value={code}>
              {t(zh, en)}
            </option>
          ))}
      </select>
    </label>
  )
}

export function TranslateSheet(props: Props) {
  const [status, setStatus] = useState<AccountStatus>()
  useEffect(() => {
    if (!native.available) return
    void native
      .accountStatus()
      .then(setStatus)
      .catch(() => {})
  }, [props.confirm])
  const origin = props.origin || status?.origin || ''
  const official = officialUrl(props.url, origin)
  return (
    <section
      className="ocr-sheet translate-sheet"
      role="dialog"
      aria-label={t('翻译', 'Translate')}
      onKeyDown={(e) => {
        e.stopPropagation()
        if (e.key === 'Escape') {
          e.preventDefault()
          props.close()
        }
      }}
      onPointerDown={(e) => e.stopPropagation()}
      onContextMenu={(e) => {
        e.preventDefault()
        e.stopPropagation()
        props.close()
      }}
    >
      <header>
        <h2>{t('翻译', 'Translate')}</h2>
        <button onClick={props.close}>{t('关闭', 'Close')}</button>
      </header>
      <p>
        {t(
          '打开面板不会发送。翻译只发送遮挡后识别出的文字，译图留在本机。',
          'Opening this panel sends nothing. Translation sends only text read after redaction. The translated view stays on this device.',
        )}
      </p>
      <label>
        {t('当前配置', 'Current profile')}
        <select
          value={props.active}
          aria-label={t('当前配置', 'Current profile')}
          onChange={(e) => props.select(e.target.value)}
        >
          {props.profiles.length === 0 && <option value="">{t('默认', 'Default')}</option>}
          {props.profiles.map((profile) => (
            <option key={profile.id} value={profile.id}>
              {profile.name}
            </option>
          ))}
        </select>
      </label>
      <div className="ai-presets">
        <button type="button" onClick={props.add}>
          {t('新建配置', 'New profile')}
        </button>
        <button type="button" disabled={!props.active} onClick={props.remove}>
          {t('删除配置', 'Delete profile')}
        </button>
      </div>
      <label>
        {t('服务来源', 'Service')}
        <select
          aria-label={t('服务来源', 'Service')}
          value={official ? 'official' : 'custom'}
          onChange={(e) => {
            if (e.target.value === 'official' && origin) props.setUrl(origin)
            else if (official) props.setUrl('')
          }}
        >
          <option value="official">{t('官方', 'Official')}</option>
          <option value="custom">{t('自备服务', 'Your own service')}</option>
        </select>
      </label>
      {official ? (
        <>
          <p>
            {t(
              '官方翻译使用账号积分。打开面板不会发送。翻译只发送遮挡后识别出的文字。',
              'Official translation uses account credits. Opening this panel sends nothing. Translation sends only text read after redaction.',
            )}
          </p>
          <AccountBox compact />
        </>
      ) : (
        <>
          <label>
            {t('翻译服务地址', 'Translation service URL')}
            <input
              value={props.url}
              aria-label={t('翻译服务地址', 'Translation service URL')}
              placeholder="https://"
              onChange={(e) => props.setUrl(e.target.value)}
            />
          </label>
          <label>
            {t('接口密钥', 'API key')}
            <input
              type="password"
              value={props.apiKey}
              aria-label={t('接口密钥', 'API key')}
              placeholder={props.keySet ? t('已保存，留空则保持', 'Saved. Leave blank to keep') : ''}
              onChange={(e) => props.setApiKey(e.target.value)}
            />
          </label>
        </>
      )}
      <div className="translate-langs">
        <Language
          label={t('原文', 'Source')}
          value={props.sourceLang}
          allowAuto
          change={props.setSourceLang}
        />
        <Language
          label={t('译文', 'Target')}
          value={props.targetLang}
          allowAuto={false}
          change={props.setTargetLang}
        />
      </div>
      {props.bilingual && props.translated && (
        <div className="translate-pair">
          <pre>{props.sourceText}</pre>
          <pre>{props.translated}</pre>
        </div>
      )}
      {props.confirm && (
        <p>
          {t(
            `将使用官方翻译发送遮挡后识别出的文字。本次预计消耗 ${status?.translate_cost ?? 0} 积分，当前余额 ${status ? creditsOf(status) : 0}。失败会退回。`,
            `This will send only text read after redaction to official translation. This request expects ${status?.translate_cost ?? 0} credits. Current balance: ${status ? creditsOf(status) : 0}. Failed requests are refunded.`,
          )}
          <button className="primary" onClick={props.accept}>
            {t('同意并翻译', 'Agree and translate')}
          </button>
        </p>
      )}
      <footer>
        <button onClick={props.save}>{t('保存设置', 'Save settings')}</button>
        <button
          aria-pressed={props.bilingual}
          onClick={() => props.setBilingual(!props.bilingual)}
        >
          {t('双语对照', 'Side by side')}
        </button>
        <button disabled={!props.translated} onClick={props.copy}>
          {t('复制译文', 'Copy translation')}
        </button>
        <button disabled={!props.ready || props.busy} onClick={props.saveBitmap}>
          {t('保存译图', 'Save translated image')}
        </button>
        <button disabled={!props.ready || props.busy} onClick={props.pinBitmap}>
          {t('贴出译图', 'Pin translated image')}
        </button>
        <button className="primary" disabled={props.busy} onClick={props.run}>
          {props.busy ? t('正在翻译', 'Translating') : t('翻译', 'Translate')}
        </button>
      </footer>
    </section>
  )
}
