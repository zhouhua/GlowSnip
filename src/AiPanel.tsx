import { useEffect, useState } from 'react'
import { native, type AiSession, type AiTurn } from './native'
import { t, errorText } from './strings'
import { blocks } from './aiMarkdown'

export function AiPanel() {
  const [items, setItems] = useState<AiSession[]>([])
  const [query, setQuery] = useState('')
  const [active, setActive] = useState<number>()
  const [turns, setTurns] = useState<AiTurn[]>([])
  const [image, setImage] = useState('')
  const [prompt, setPrompt] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [title, setTitle] = useState('')

  async function refresh() {
    try {
      setItems(await native.aiList(query))
    } catch (e) {
      if (String(e) !== 'denied') setError(errorText(e))
    }
  }
  useEffect(() => {
    void refresh()
  }, [])
  useEffect(() => {
    return () => {
      if (image) URL.revokeObjectURL(image)
    }
  }, [image])

  async function open(id: number) {
    try {
      const [meta, next, bytes] = await native.aiGet(id)
      setActive(id)
      setTitle(meta.title)
      setTurns(next)
      if (image) URL.revokeObjectURL(image)
      setImage(URL.createObjectURL(new Blob([Uint8Array.from(bytes)], { type: 'image/png' })))
    } catch (e) {
      setError(errorText(e))
    }
  }

  async function ask() {
    if (!active || !prompt.trim() || busy) return
    setBusy(true)
    setError('')
    try {
      const answer = await native.aiAsk('session', active, 0, prompt.trim(), active, false, Date.now(), false)
      setTurns((prev) => [...prev, { role: 'user', text: prompt.trim() }, { role: 'assistant', text: answer.text }])
      setPrompt('')
      await refresh()
    } catch (e) {
      if (String(e) !== 'stopped') setError(errorText(e))
    } finally {
      setBusy(false)
    }
  }

  const visible = items

  return (
    <div className="ai-panel">
      <div className="library-head">
        <h1>{t('AI 对话', 'AI chats')}</h1>
        <label className="finder">
          <input
            type="search"
            value={query}
            placeholder={t('搜索会话', 'Search chats')}
            onChange={(e) => {
              setQuery(e.target.value)
              void native
                .aiList(e.target.value)
                .then(setItems)
                .catch((err) => {
                  if (String(err) !== 'denied') setError(errorText(err))
                })
            }}
          />
        </label>
      </div>
      {error && (
        <div className="library-error" role="alert">
          {error}
        </div>
      )}
      <div className="ai-layout">
        <div className="ai-list">
          {visible.map((item) => (
            <button
              key={item.id}
              aria-current={item.id === active ? 'true' : undefined}
              onClick={() => void open(item.id)}
            >
              <strong>{item.title}</strong>
              <small>{item.favorite ? t('已收藏', 'Favorite') : ''}</small>
            </button>
          ))}
          {!visible.length && <p>{t('还没有会话', 'No chats yet')}</p>}
        </div>
        {active && (
          <div className="ai-detail">
            {image && <img src={image} alt="" />}
            <input value={title} onChange={(e) => setTitle(e.target.value)} aria-label={t('会话标题', 'Chat title')} />
            <div className="ai-detail-actions">
              <button
                onClick={() =>
                  void native
                    .aiRename(active, title)
                    .then(refresh)
                    .catch((e) => setError(errorText(e)))
                }
              >
                {t('重命名', 'Rename')}
              </button>
              <button
                onClick={() => {
                  const item = items.find((entry) => entry.id === active)
                  void native
                    .aiStar(active, !item?.favorite)
                    .then(refresh)
                    .catch((e) => setError(errorText(e)))
                }}
              >
                {t('收藏', 'Favorite')}
              </button>
              <button onClick={() => void native.aiExport(active).catch((e) => String(e) !== 'dismissed' && setError(errorText(e)))}>
                {t('导出 Markdown', 'Export Markdown')}
              </button>
              <button
                onClick={() =>
                  void native
                    .aiDelete(active)
                    .then(() => {
                      setActive(undefined)
                      setTurns([])
                      return refresh()
                    })
                    .catch((e) => setError(errorText(e)))
                }
              >
                {t('删除', 'Delete')}
              </button>
            </div>
            <div className="ai-chat">
              {turns.map((turn, i) => (
                <div key={i} className={turn.role === 'user' ? 'ai-ask' : 'ai-answer'}>
                  {turn.role === 'assistant'
                    ? blocks(turn.text).map((block, n) =>
                        block.kind === 'code' || block.kind === 'math' ? (
                          <pre key={n}>{block.text}</pre>
                        ) : (
                          <p key={n}>{block.text}</p>
                        ),
                      )
                    : turn.text}
                </div>
              ))}
            </div>
            <textarea
              value={prompt}
              placeholder={t('继续追问…', 'Ask a follow-up…')}
              onChange={(e) => setPrompt(e.target.value)}
            />
            <button className="primary" disabled={busy} onClick={() => void ask()}>
              {busy ? t('正在回答', 'Answering') : t('发送', 'Send')}
            </button>
          </div>
        )}
      </div>
    </div>
  )
}
