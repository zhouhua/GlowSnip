import { useEffect, useRef, useState, type ReactNode } from 'react'
import { ImageOff, X } from 'lucide-react'
import {
  native,
  type PinCard,
  type Change,
  type HistoryEntry,
  type Batch,
  type Policy,
} from './native'
import { t } from './strings'
import { clock } from './history'
export const defaultName = t('截图', 'Screenshot')
export const titleOf = (e: HistoryEntry) => e.title || defaultName + ' ' + clock(e.created)
export type Prompt =
  | { op: 'clear' }
  | { op: 'bulk'; ids: number[]; count: number }
  | { op: 'delete' | 'rename' | 'unstar'; item: HistoryEntry }
  | { op: 'policy'; policy: Policy }
export function Picture({ item, full = false }: { item: HistoryEntry | PinCard; full?: boolean }) {
  const pin = 'key' in item
  const key = pin ? item.key : item.id
  const node = useRef<HTMLDivElement>(null)
  const [src, setSrc] = useState('')
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let stale = false,
      url = ''
    const load = async () => {
      try {
        const raw = await (pin ? native.pinPreview(key) : native.historyImage(key, !full))
        if (stale) return
        url = URL.createObjectURL(new Blob([raw], { type: 'image/png' }))
        setSrc(url)
      } catch {
        if (!stale) setFailed(true)
      }
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) {
          observer.disconnect()
          void load()
        }
      },
      { rootMargin: '150px' },
    )
    if (full) void load()
    else observer.observe(node.current!)
    return () => {
      stale = true
      observer.disconnect()
      if (url) URL.revokeObjectURL(url)
    }
  }, [key, pin, full])
  return (
    <div ref={node} className={'history-image' + (full ? ' large-image' : '')}>
      {src ? (
        <img src={src} alt={pin ? t('贴图预览', 'Pin preview') : titleOf(item)} draggable={false} />
      ) : failed ? (
        <ImageOff aria-label={t('加载失败', 'Load failed')} />
      ) : null}
    </div>
  )
}

export function Modal({
  close,
  children,
  large = false,
}: {
  close: () => void
  children: ReactNode
  large?: boolean
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const el = ref.current!
    el.showModal()
    return () => el.close()
  }, [])
  return (
    <dialog
      className={large ? 'picture-dialog' : 'library-dialog'}
      ref={ref}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) close()
      }}
    >
      <div>{children}</div>
    </dialog>
  )
}

export function Confirm({
  prompt,
  close,
  accept,
}: {
  prompt: Prompt
  close: () => void
  accept: (change: Change) => void
}) {
  const [title, setTitle] = useState('item' in prompt ? titleOf(prompt.item) : '')
  const [dropAi, setDropAi] = useState(false)
  const rename = prompt.op === 'rename'
  const dropping = prompt.op === 'delete' || prompt.op === 'bulk'
  const copy = {
    bulk: [
      t('批量删除普通记录？', 'Delete selected captures?'),
      prompt.op === 'bulk'
        ? t(
            '将删除 ' + prompt.count + ' 条普通记录，跳过已收藏的项目。此操作无法撤销。',
            'Delete ' +
              prompt.count +
              ' non-favorites. Favorites are skipped. This cannot be undone.',
          )
        : '',
    ],
    clear: [
      t('清空普通历史？', 'Clear history?'),
      t(
        '将删除所有未收藏的历史记录。收藏、贴图、另存的文件和 AI 会话会保留。',
        'Deletes all non-favorites. Pins, favorites, saved files and AI sessions stay intact.',
      ),
    ],
    delete: [
      t('删除这张截图？', 'Delete this screenshot?'),
      t(
        '此操作无法撤销。独立贴图、另存的文件和未勾选的 AI 会话会保留。',
        'This cannot be undone. Pins, saved files and unchecked AI sessions stay intact.',
      ),
    ],
    rename: [t('重命名', 'Rename'), t('标题仅保存在本机。', 'Titles stay on this device.')],
    policy: [
      t('调整历史保留策略？', 'Change retention?'),
      t(
        '超过新期限或容量的普通记录会被立即清理。收藏不受影响。',
        'Older items beyond the new limits will be removed immediately. Favorites are exempt.',
      ),
    ],
    unstar: [
      t('取消收藏？', 'Remove favorite?'),
      t(
        '此截图已超出保留策略，取消收藏后可能被立即清理。',
        'This capture can expire immediately under your current limits.',
      ),
    ],
  }[prompt.op]
  return (
    <Modal close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          switch (prompt.op) {
            case 'bulk':
              accept({ op: 'batch', ids: prompt.ids, action: { type: 'delete' }, dropAi })
              break
            case 'clear':
              accept(prompt)
              break
            case 'rename':
              accept({ op: 'rename', id: prompt.item.id, title })
              break
            case 'delete':
              accept({ op: 'delete', id: prompt.item.id, dropAi })
              break
            case 'policy':
              accept({ op: 'settings', policy: prompt.policy })
              break
            case 'unstar':
              accept({ op: 'favorite', value: false, id: prompt.item.id })
              break
          }
        }}
      >
        <h2>{copy[0]}</h2>
        <p>{copy[1]}</p>
        {rename && (
          <input
            aria-label={copy[0]}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            maxLength={100}
            autoFocus
            onFocus={(e) => e.target.select()}
          />
        )}
        {dropping && (
          <label className="check">
            <input
              type="checkbox"
              checked={dropAi}
              onChange={(e) => setDropAi(e.target.checked)}
            />
            {t('同时删除关联的 AI 会话', 'Also delete related AI sessions')}
          </label>
        )}
        <footer>
          <button type="button" onClick={close}>
            {t('取消', 'Cancel')}
          </button>
          <button className={rename || prompt.op === 'policy' ? 'primary' : 'danger'}>
            {rename
              ? t('保存', 'Save')
              : prompt.op === 'delete'
                ? t('删除', 'Delete')
                : t('确认', 'Confirm')}
          </button>
        </footer>
      </form>
    </Modal>
  )
}

export function TagDialog({
  items,
  all,
  apply,
  close,
}: {
  items: HistoryEntry[]
  all: string[]
  apply: (a: Batch) => void
  close: () => void
}) {
  const [name, setName] = useState('')
  const used = [...new Set(items.flatMap((i) => i.tags ?? []))]
  const available = all.filter((tag) => !items.every((i) => i.tags?.includes(tag)))
  return (
    <Modal close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (name.trim()) apply({ type: 'add', tag: name.trim() })
        }}
      >
        <h2>{t('管理标签', 'Manage tags')}</h2>
        <p>
          {t('所选记录', 'Selected')} · {items.length}
        </p>
        {used.length > 0 && (
          <div className="tag-chips">
            {used.map((tag) => (
              <button
                type="button"
                key={tag}
                title={t('从所选记录移除', 'Remove from selection')}
                onClick={() => apply({ type: 'remove', tag })}
              >
                {tag}
                <X size={14} />
              </button>
            ))}
          </div>
        )}
        <input
          autoFocus
          maxLength={32}
          placeholder={t('输入标签名称', 'Enter a tag')}
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
        {available.length > 0 && (
          <div className="tag-chips">
            {available.map((tag) => (
              <button type="button" key={tag} onClick={() => setName(tag)}>
                + {tag}
              </button>
            ))}
          </div>
        )}
        <footer>
          <button type="button" onClick={close}>
            {t('取消', 'Cancel')}
          </button>
          <button className="primary" disabled={!name.trim()}>
            {t('添加标签', 'Add tag')}
          </button>
        </footer>
      </form>
    </Modal>
  )
}
