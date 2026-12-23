import { useEffect, useState } from 'react'
import { t } from './strings'
import { blocks } from './aiMarkdown'
import { AccountBox, creditsOf, officialUrl, type AccountStatus } from './AccountBox'
import { native } from './native'

export type AiTurn = { role: 'user' | 'assistant'; text: string }

export type AiProfile = {
  id: string
  name: string
  url: string
  model: string
  has_key: boolean
}

type Props = {
  url: string
  model: string
  keySet: boolean
  apiKey: string
  prompt: string
  turns: AiTurn[]
  draft: string
  busy: boolean
  temporary: boolean
  confirm: boolean
  host: string
  profiles: AiProfile[]
  active: string
  setUrl: (url: string) => void
  setModel: (model: string) => void
  setApiKey: (key: string) => void
  setPrompt: (prompt: string) => void
  setTemporary: (on: boolean) => void
  save: () => void
  test: () => void
  ask: (prompt: string, regenerate?: boolean) => void
  stop: () => void
  copy: (text: string) => void
  accept: () => void
  close: () => void
  origin?: string
  select: (id: string) => void
  add: () => void
  remove: () => void
}

const providers = [
  ['official', '官方', 'Official', ''],
  ['custom', '自定义', 'Custom', ''],
  ['local', '本机服务', 'Local service', 'http://127.0.0.1:11434/v1'],
  ['compat', 'OpenAI 兼容', 'OpenAI compatible', 'https://api.openai.com/v1'],
  ['bailian', '阿里百炼', 'Alibaba Bailian', 'https://dashscope.aliyuncs.com/compatible-mode/v1'],
] as const

const presets = [
  ['总结画面', 'Summarize'],
  ['提取文字', 'Extract text'],
  ['解释代码', 'Explain code'],
  ['提取表格', 'Extract table'],
  ['提取公式', 'Extract formula'],
] as const

function Reply({ text }: { text: string }) {
  return (
    <div className="ai-reply">
      {blocks(text).map((block, i) =>
        block.kind === 'code' || block.kind === 'math' ? (
          <pre key={i}>{block.text}</pre>
        ) : block.kind === 'h' ? (
          <strong key={i}>{block.text}</strong>
        ) : block.kind === 'li' ? (
          <div key={i}>• {block.text}</div>
        ) : (
          <p key={i}>{block.text}</p>
        ),
      )}
    </div>
  )
}

export function AiSheet(props: Props) {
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
      className="ocr-sheet ai-sheet"
      role="dialog"
      aria-label={t('AI 助手', 'AI assistant')}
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
        <h2>{t('AI 助手', 'AI assistant')}</h2>
        <button onClick={props.close}>{t('关闭', 'Close')}</button>
      </header>
      <p>
        {t(
          '打开面板不会发送。提问时才会发出当前选区处理后的图片和你的问题。',
          'Opening this panel sends nothing. Asking sends the processed selection image and your question.',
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
        {t('服务商', 'Provider')}
        <select
          aria-label={t('服务商', 'Provider')}
          value={
            official
              ? 'official'
              : (providers.find((item) => item[3] && item[3] === props.url)?.[0] ?? 'custom')
          }
          onChange={(e) => {
            const next = providers.find((item) => item[0] === e.target.value)
            if (next?.[0] === 'official' && origin) {
              props.setUrl(origin)
              props.setModel('qwen3-vl-plus')
              return
            }
            if (next?.[3]) props.setUrl(next[3])
            if (next?.[0] === 'bailian') props.setModel('qwen3-vl-plus')
          }}
        >
          {providers.map(([id, zh, en]) => (
            <option key={id} value={id}>
              {t(zh, en)}
            </option>
          ))}
        </select>
      </label>
      {official ? (
        <>
          <p>
            {t(
              '官方服务由账号积分计费。打开面板不会发送。提问时才会发出当前选区处理后的图片和你的问题。',
              'Official service is billed with account credits. Opening this panel sends nothing. Asking sends the processed selection image and your question.',
            )}
          </p>
          <AccountBox compact />
        </>
      ) : (
        <>
          <label>
            {t('服务地址', 'Service URL')}
            <input
              value={props.url}
              aria-label={t('服务地址', 'Service URL')}
              placeholder="https://"
              onChange={(e) => props.setUrl(e.target.value)}
            />
          </label>
          <label>
            {t('模型', 'Model')}
            <input
              value={props.model}
              aria-label={t('模型', 'Model')}
              onChange={(e) => props.setModel(e.target.value)}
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
      <div className="ai-presets">
        {presets.map(([zh, en]) => (
          <button key={zh} disabled={props.busy} onClick={() => props.ask(t(zh, en))}>
            {t(zh, en)}
          </button>
        ))}
      </div>
      <div className="ai-chat">
        {props.turns.map((turn, i) => (
          <div key={i} className={turn.role === 'user' ? 'ai-ask' : 'ai-answer'}>
            {turn.role === 'assistant' ? <Reply text={turn.text} /> : turn.text}
            {turn.role === 'assistant' && (
              <div className="ai-turn-actions">
                <button onClick={() => props.copy(turn.text)}>{t('复制', 'Copy')}</button>
                {i === props.turns.length - 1 && (
                  <button disabled={props.busy} onClick={() => props.ask(props.turns[i - 1]?.text ?? '', true)}>
                    {t('重新生成', 'Regenerate')}
                  </button>
                )}
              </div>
            )}
          </div>
        ))}
        {props.busy && props.draft && <Reply text={props.draft} />}
      </div>
      {props.confirm && (
        <p>
          {official
            ? t(
                `将使用官方服务发送当前选区处理后的图片和你的问题。本次预计消耗 ${status?.ask_cost ?? 0} 积分，当前余额 ${status ? creditsOf(status) : 0}。失败会退回。`,
                `This will send the processed selection image and your question to the official service. This request expects ${status?.ask_cost ?? 0} credits. Current balance: ${status ? creditsOf(status) : 0}. Failed requests are refunded.`,
              )
            : t(
                '将向 ' + props.host + ' 发送当前选区处理后的图片和你的问题。',
                'This will send the processed selection image and your question to ' + props.host + '.',
              )}
          <button className="primary" onClick={props.accept}>
            {t('同意并发送', 'Agree and send')}
          </button>
        </p>
      )}
      <textarea
        value={props.prompt}
        aria-label={t('针对这张截图提问', 'Ask about this capture')}
        placeholder={t('针对这张截图提问…', 'Ask about this capture…')}
        maxLength={4000}
        onChange={(e) => props.setPrompt(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault()
            props.ask(props.prompt)
          }
        }}
      />
      <footer>
        <label className="ai-temp">
          <input
            type="checkbox"
            checked={props.temporary}
            onChange={(e) => props.setTemporary(e.target.checked)}
          />
          {t('临时会话', 'Temporary session')}
        </label>
        <button onClick={props.save}>{t('保存设置', 'Save settings')}</button>
        <button onClick={props.test}>{t('测试连接', 'Test connection')}</button>
        {props.busy ? (
          <button onClick={props.stop}>{t('停止', 'Stop')}</button>
        ) : (
          <button className="primary" onClick={() => props.ask(props.prompt)}>
            {t('发送', 'Send')}
          </button>
        )}
      </footer>
    </section>
  )
}
