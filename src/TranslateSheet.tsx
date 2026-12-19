import { t } from './strings'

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
  setUrl: (url: string) => void
  setSourceLang: (lang: string) => void
  setTargetLang: (lang: string) => void
  setApiKey: (key: string) => void
  setBilingual: (on: boolean) => void
  save: () => void
  run: () => void
  copy: () => void
  saveBitmap: () => void
  pinBitmap: () => void
  close: () => void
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
