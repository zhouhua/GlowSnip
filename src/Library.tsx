import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  History,
  Star,
  Scan,
  Settings,
  LayoutGrid,
  List,
  Copy,
  Download,
  Pencil,
  Pin,
  Trash2,
  Search,
  X,
  Expand,
  LockKeyhole,
  ImageOff,
  Check,
  SquarePen,
  Images,
  ArrowRight,
} from 'lucide-react'
import {
  native,
  type Catalog,
  type Change,
  type Edit,
  type HistoryEntry,
  type Policy,
} from './native'
import { t, zh, errorText, mod } from './strings'
import { groups, clock, dayKey } from './history'
import { Editor } from './Editor'
import './library.css'

type Props = {
  start: () => void
  busy: boolean
  shortcut: ReactNode
  openRecorder: () => void
  warning: string
  permission: ReactNode
  needsPermission: boolean
  guiding: boolean
  preferences: ReactNode
  children: ReactNode
}
type Page = 'history' | 'favorites' | 'settings'
type Draft = { id: number; edit: Edit; image: ImageData }
type Prompt =
  | { op: 'clear' }
  | { op: 'delete' | 'rename' | 'unstar'; item: HistoryEntry }
  | { op: 'policy'; policy: Policy }
const names = {
  history: t('历史记录', 'History'),
  favorites: t('我的收藏', 'Favorites'),
  settings: t('偏好设置', 'Preferences'),
}
const sourceNames = {
  copy: t('复制截图', 'Copied'),
  save: t('保存截图', 'Saved'),
  edit: t('编辑副本', 'Edited'),
}
const defaultName = t('截图', 'Screenshot')
const titleOf = (e: HistoryEntry) => e.title || defaultName + ' ' + clock(e.created)
const bytes = (n: number) =>
  n < 1000000 ? Math.ceil(n / 1000) + ' KB' : (n / 1000000).toFixed(1) + ' MB'
const initial: Catalog = { items: [], policy: { enabled: true, days: 7, mb: 500 } }

function Picture({ item, full = false }: { item: HistoryEntry; full?: boolean }) {
  const node = useRef<HTMLDivElement>(null)
  const [src, setSrc] = useState('')
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let stale = false,
      url = ''
    const load = async () => {
      try {
        const raw = await native.historyImage(item.id, !full)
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
  }, [item.id, full])
  return (
    <div ref={node} className={'history-image' + (full ? ' large-image' : '')}>
      {src ? (
        <img src={src} alt={titleOf(item)} draggable={false} />
      ) : failed ? (
        <ImageOff aria-label={t('加载失败', 'Load failed')} />
      ) : null}
    </div>
  )
}

function Modal({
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

function Confirm({
  prompt,
  close,
  accept,
}: {
  prompt: Prompt
  close: () => void
  accept: (change: Change) => void
}) {
  const [title, setTitle] = useState('item' in prompt ? titleOf(prompt.item) : '')
  const rename = prompt.op === 'rename'
  const copy = {
    clear: [
      t('清空普通历史？', 'Clear history?'),
      t(
        '将删除所有未收藏的历史记录。收藏、贴图和另存的文件会保留。',
        'Deletes all non-favorites. Pins, favorites and saved files stay intact.',
      ),
    ],
    delete: [
      t('删除这张截图？', 'Delete this screenshot?'),
      t(
        '此操作无法撤销。独立贴图和另存的文件会保留。',
        'This cannot be undone. Pins and saved files stay intact.',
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
            case 'clear':
              accept(prompt)
              break
            case 'rename':
              accept({ op: 'rename', id: prompt.item.id, title })
              break
            case 'delete':
              accept({ op: 'delete', id: prompt.item.id })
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

export function Library(props: Props) {
  const [page, setPage] = useState<Page>('history')
  const [catalog, setCatalog] = useState(initial)
  const [loaded, setLoaded] = useState(false)
  const [query, setQuery] = useState('')
  const [kind, setKind] = useState('')
  const [list, setList] = useState(localStorage.libraryView === 'list')
  const [selected, setSelected] = useState<number>()
  const [preview, setPreview] = useState<number>()
  const [prompt, setPrompt] = useState<Prompt>()
  const [message, setMessage] = useState('')
  const [failure, setFailure] = useState('')
  const [draft, setDraft] = useState<Draft>()
  const pending = useRef(false)
  const serial = useRef(0)
  const search = useRef<HTMLInputElement>(null)
  const { items, policy } = catalog
  const favorites = items.filter((e) => e.favorite).length
  const usage = items.reduce((sum, e) => sum + (e.favorite ? 0 : e.bytes), 0)
  const sections = groups(items, page === 'favorites', query, kind, defaultName)
  const visible = Array.from(sections.values()).flat()
  const pick = visible.find((e) => e.id === selected) ?? visible[0]
  const enlarged = items.find((e) => e.id === preview)
  const today = new Date(),
    yesterday = new Date()
  yesterday.setDate(today.getDate() - 1)
  const day = (key: string) =>
    key === dayKey(+today)
      ? t('今天', 'Today')
      : key === dayKey(+yesterday)
        ? t('昨天', 'Yesterday')
        : key

  async function update(change: Change = { op: 'list' }) {
    if (!native.available) return
    const seq = ++serial.current
    try {
      const next = await native.history(change)
      if (seq !== serial.current) return
      setCatalog(next)
      setFailure('')
      setPreview((id) => (next.items.some((e) => e.id === id) ? id : undefined))
    } catch (e) {
      if (seq === serial.current) setFailure(errorText(e))
    } finally {
      if (seq === serial.current) setLoaded(true)
    }
  }
  useEffect(() => {
    if (!native.available) return
    const refresh = () => void update()
    const subscription = native.onHistory(refresh)
    subscription.then(refresh).catch(() => setFailure(errorText('storage')))
    window.addEventListener('focus', refresh)
    return () => {
      serial.current++
      window.removeEventListener('focus', refresh)
      void subscription.then((stop) => stop())
    }
  }, [])
  useEffect(() => {
    if (!message) return
    const timer = setTimeout(() => setMessage(''), 1800)
    return () => clearTimeout(timer)
  }, [message])
  function changePage(next: Page) {
    setMessage('')
    setPage(next)
    setKind('')
    setQuery('')
    setSelected(undefined)
  }
  function toggle(item: HistoryEntry) {
    if (
      item.favorite &&
      (Date.now() - item.created >= policy.days * 86400000 ||
        usage + item.bytes > policy.mb * 1000000)
    ) {
      setPrompt({ op: 'unstar', item })
      return
    }
    void update({ op: 'favorite', id: item.id, value: !item.favorite })
  }
  async function output(item: HistoryEntry, action: 'copy' | 'save' | 'pin') {
    if (pending.current) return
    pending.current = true
    setFailure('')
    try {
      await native.historyOutput(item.id, action)
      setMessage(
        { copy: t('已复制', 'Copied'), save: t('已保存', 'Saved'), pin: t('已贴到桌面', 'Pinned') }[
          action
        ],
      )
      if (action === 'pin') setPreview(undefined)
    } catch (e) {
      if (e !== 'dismissed') setFailure(errorText(e))
    } finally {
      pending.current = false
    }
  }
  async function edit(item: HistoryEntry) {
    if (pending.current) return
    pending.current = true
    let token: number | undefined
    try {
      const active = await native.historyBegin(item.id)
      token = active.id
      const raw = await native.historyPixels(active.id)
      const image = new ImageData(new Uint8ClampedArray(raw), item.width, item.height)
      setPreview(undefined)
      setDraft({ ...active, image })
    } catch (e) {
      if (token !== undefined) await native.historyFinish(token).catch(() => {})
      setFailure(errorText(e))
    } finally {
      pending.current = false
    }
  }
  async function finish(revision?: number) {
    if (!draft) return
    await native.historyFinish(draft.id, revision)
    setDraft(undefined)
    if (revision !== undefined) {
      changePage('history')
      setMessage(t('已另存为新记录', 'Saved a new copy'))
    }
    await update()
  }
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (
        draft ||
        page === 'settings' ||
        e.isComposing ||
        (document.querySelector('dialog[open]') && !enlarged) ||
        prompt
      )
        return
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault()
        search.current?.focus()
        return
      }
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return
      const item = enlarged ?? pick
      if (!item) return
      if (e.key === ' ' && !e.repeat && (enlarged || !(e.target instanceof HTMLButtonElement))) {
        e.preventDefault()
        setPreview(enlarged ? undefined : item.id)
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'c') {
        e.preventDefault()
        void output(item, 'copy')
      }
      if (!enlarged && ['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight'].includes(e.key)) {
        e.preventDefault()
        const n = visible.indexOf(item) + (e.key === 'ArrowDown' || e.key === 'ArrowRight' ? 1 : -1)
        const next = visible[n]
        if (next) {
          setSelected(next.id)
          document.getElementById('entry-' + next.id)?.scrollIntoView({ block: 'nearest' })
        }
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  })
  const star = (item: HistoryEntry) => {
    const name = item.favorite ? t('取消收藏', 'Unfavorite') : t('收藏', 'Favorite')
    return (
      <button
        className="star-entry"
        onDoubleClick={(e) => e.stopPropagation()}
        aria-pressed={item.favorite}
        aria-label={name}
        title={name}
        onClick={(e) => {
          e.stopPropagation()
          toggle(item)
        }}
      >
        <Star size={16} fill={item.favorite ? 'currentColor' : 'none'} />
      </button>
    )
  }
  const actions = (item: HistoryEntry) => (
    <div
      className="entry-actions"
      onDoubleClick={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
    >
      <button title={t('预览 · 空格', 'Preview · Space')} onClick={() => setPreview(item.id)}>
        <Expand />
      </button>
      <button title={t('复制', 'Copy') + ' · ' + mod + '+C'} onClick={() => output(item, 'copy')}>
        <Copy />
      </button>
      <button title={t('编辑副本', 'Edit a copy')} onClick={() => edit(item)}>
        <Pencil />
      </button>
      <button title={t('贴到桌面', 'Pin to desktop')} onClick={() => output(item, 'pin')}>
        <Pin />
      </button>
      <button title={t('另存 PNG', 'Save PNG')} onClick={() => output(item, 'save')}>
        <Download />
      </button>
      <button title={t('重命名', 'Rename')} onClick={() => setPrompt({ op: 'rename', item })}>
        <SquarePen />
      </button>
      <button
        className="remove"
        title={t('删除', 'Delete')}
        onClick={() => setPrompt({ op: 'delete', item })}
      >
        <Trash2 />
      </button>
    </div>
  )
  const details = (item: HistoryEntry) => (
    <div className="entry-caption">
      <div>
        <strong>{titleOf(item)}</strong>
        <small>
          {sourceNames[item.kind]} · {item.width} × {item.height} ·{' '}
          {clock(item.created).slice(0, 5)}
        </small>
      </div>
      {star(item)}
    </div>
  )
  function policyChange(next: Policy) {
    if ((next.days < policy.days || next.mb < policy.mb) && items.length > favorites)
      setPrompt({ op: 'policy', policy: next })
    else void update({ op: 'settings', policy: next })
  }
  if (draft)
    return (
      <>
        <Editor
          id={draft.id}
          pin={{ image: draft.image, edit: draft.edit, finish, history: true }}
        />
        <div className="edit-note">
          {t('编辑副本 · 完成后原图仍保留', 'Editing a copy · The original will be kept')}
        </div>
      </>
    )
  const notice = failure || props.warning
  return (
    <main className="library">
      <aside>
        <div className="brand">
          <img src="/mark.svg" alt="" />
          GlowSnip
        </div>
        <button
          className="capture-btn"
          disabled={props.busy || !native.available}
          onClick={props.start}
        >
          <Scan size={18} />
          {props.busy ? t('正在准备…', 'Preparing…') : t('开始截图', 'Capture')}
        </button>
        <button
          className="shortcut-link"
          title={t('修改截图快捷键', 'Edit shortcut')}
          onClick={props.openRecorder}
        >
          {props.shortcut}
        </button>
        <nav>
          {(
            [
              ['history', History],
              ['favorites', Star],
              ['settings', Settings],
            ] as const
          ).map(([key, Icon]) => (
            <button
              key={key}
              aria-current={key === page ? 'page' : undefined}
              onClick={() => changePage(key)}
            >
              <Icon size={17} />
              {names[key]}
              {key !== 'settings' && <small>{key === 'history' ? items.length : favorites}</small>}
            </button>
          ))}
        </nav>
        <button
          className="storage"
          onClick={() => changePage('settings')}
          title={t('历史记录设置', 'History settings')}
        >
          <span>
            <LockKeyhole size={13} />
            {policy.enabled
              ? zh
                ? '本地历史 · ' + policy.days + ' 天'
                : 'On device · ' + policy.days + ' days'
              : t('历史记录已暂停', 'History paused')}
          </span>
          <i>
            <i style={{ width: Math.min(100, usage / (policy.mb * 10000)) + '%' }} />
          </i>
          <span>
            {bytes(usage)} / {policy.mb} MB
          </span>
        </button>
      </aside>
      <section className="library-body">
        <div className="library-head">
          <h1>{names[page]}</h1>
          {page !== 'settings' && (
            <>
              <label className="finder">
                <Search size={16} />
                <input
                  ref={search}
                  type="search"
                  value={query}
                  placeholder={t('搜索标题、日期或尺寸', 'Title, date or size')}
                  onChange={(e) => setQuery(e.target.value)}
                />
              </label>
              <select
                value={kind}
                onChange={(e) => setKind(e.target.value)}
                aria-label={t('筛选类型', 'Filter captures')}
              >
                <option value="">{t('全部类型', 'All types')}</option>
                {Object.entries(sourceNames).map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </select>
              <div className="view-pick">
                {[LayoutGrid, List].map((Icon, i) => (
                  <button
                    key={i}
                    title={i ? t('列表', 'List') : t('网格', 'Grid')}
                    aria-pressed={list === !!i}
                    onClick={() => {
                      setList(!!i)
                      localStorage.libraryView = i ? 'list' : 'grid'
                    }}
                  >
                    <Icon size={17} />
                  </button>
                ))}
              </div>
            </>
          )}
        </div>
        {notice && (
          <div className="library-error" role="alert">
            {notice} {failure && <button onClick={() => update()}>{t('重试', 'Retry')}</button>}
          </div>
        )}
        {props.needsPermission && page !== 'settings' && (
          <div className="auth-row">{props.permission}</div>
        )}
        {props.guiding && (
          <div className="guide-text">
            {t(
              '将浮条里的图标拖入列表并打开开关。必要时重启 GlowSnip。',
              'Drag the icon into the list, enable access and restart GlowSnip if needed.',
            )}
          </div>
        )}
        {page === 'settings' ? (
          <div className="settings-scroll">
            <h2>{t('截图', 'Capture')}</h2>
            <div className="setting-box">
              {props.preferences}
              {props.permission}
            </div>
            <h2>{t('历史与隐私', 'History and privacy')}</h2>
            <div className="setting-box">
              <div className="pref">
                <History size={17} />
                <span>{t('自动记录截图', 'Record captures')}</span>
                <button
                  className="toggle"
                  aria-label={t('自动记录截图', 'Record captures')}
                  aria-pressed={policy.enabled}
                  onClick={() => policyChange({ ...policy, enabled: !policy.enabled })}
                >
                  <i />
                </button>
              </div>
              <div className="pref">
                <span>{t('普通记录保留时间', 'Keep captures for')}</span>
                <select
                  value={policy.days}
                  onChange={(e) => policyChange({ ...policy, days: +e.target.value })}
                >
                  {[1, 7, 14, 30, 90].map((d) => (
                    <option key={d} value={d}>
                      {d}
                      {zh ? ' 天' : d === 1 ? ' day' : ' days'}
                    </option>
                  ))}
                </select>
              </div>
              <div className="pref">
                <span>{t('普通记录容量上限', 'Storage limit')}</span>
                <select
                  value={policy.mb}
                  onChange={(e) => policyChange({ ...policy, mb: +e.target.value })}
                >
                  {[100, 500, 1000, 2000].map((n) => (
                    <option key={n} value={n}>
                      {n} MB
                    </option>
                  ))}
                </select>
              </div>
              <div className="pref">
                <span>{t('收藏不受以上限制', 'Favorites are exempt')}</span>
                <button
                  className="clear-history"
                  disabled={items.length === favorites}
                  onClick={() => setPrompt({ op: 'clear' })}
                >
                  {t('清空普通历史', 'Clear history')}
                </button>
              </div>
            </div>
            <p>
              {t(
                '图片、标题和标注在本机加密保存。暂停记录不会删除已有截图。贴图恢复选项在菜单栏或托盘的「贴图」中。',
                'Images, titles and annotations are encrypted locally. Pausing leaves existing captures intact. Pin settings are available from the tray menu.',
              )}
            </p>
          </div>
        ) : !visible.length ? (
          <div className="library-empty">
            <div className="empty-art">
              {page === 'favorites' ? <Star /> : query || kind ? <Search /> : <Images />}
            </div>
            <h2>
              {!loaded && native.available
                ? t('读取中…', 'Loading…')
                : query || kind
                  ? t('没有匹配的截图', 'No matches')
                  : page === 'favorites'
                    ? t('还没有收藏', 'No favorites yet')
                    : policy.enabled
                      ? t('还没有截图', 'No captures yet')
                      : t('历史记录已暂停', 'History paused')}
            </h2>
            <p>
              {query || kind
                ? t('试试其他关键词或清除筛选。', 'Try another keyword or clear filters.')
                : page === 'favorites'
                  ? t('点击截图旁的星标，即可在这里找到它。', 'Star a capture to find it here.')
                  : policy.enabled
                    ? t(
                        '截图复制或另存成功后，会自动出现在这里。',
                        'Copied and saved captures will appear here.',
                      )
                    : t('在偏好设置中重新开启自动记录。', 'Resume recording in Preferences.')}
            </p>
            {query || kind ? (
              <button
                onClick={() => {
                  setKind('')
                  setQuery('')
                }}
              >
                {t('清除筛选', 'Clear filters')}
              </button>
            ) : page === 'favorites' ? (
              <button onClick={() => changePage('history')}>
                {names.history}
                <ArrowRight size={15} />
              </button>
            ) : !policy.enabled ? (
              <button onClick={() => changePage('settings')}>{names.settings}</button>
            ) : (
              <button onClick={props.start} disabled={!native.available || props.busy}>
                {t('截取第一张图片', 'Take your first capture')}
                <ArrowRight size={15} />
              </button>
            )}
          </div>
        ) : (
          <div className={list ? 'library-list' : 'library-grid'}>
            <div className="entry-scroll" key={page + kind + query}>
              {Array.from(sections, ([date, rows]) => (
                <section key={date}>
                  <h2>
                    {day(date)}
                    <small>
                      {rows.length}
                      {t(' 项', '')}
                    </small>
                  </h2>
                  <div className="cards">
                    {rows.map((item) => (
                      <article
                        key={item.id}
                        id={'entry-' + item.id}
                        tabIndex={0}
                        className={item.id === (list ? pick?.id : selected) ? 'chosen' : ''}
                        onFocus={() => setSelected(item.id)}
                        onClick={() => setSelected(item.id)}
                        onDoubleClick={() => edit(item)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' && e.target === e.currentTarget) setPreview(item.id)
                        }}
                      >
                        <Picture item={item} />
                        {!list && actions(item)}
                        {details(item)}
                      </article>
                    ))}
                  </div>
                </section>
              ))}
            </div>
            {list && pick && (
              <div className="list-detail">
                <Picture key={pick.id} item={pick} full />
                {details(pick)}
                {actions(pick)}
              </div>
            )}
          </div>
        )}
      </section>
      {props.children}
      {enlarged && (
        <Modal large close={() => setPreview(undefined)}>
          <Picture key={enlarged.id} item={enlarged} full />
          <div className="preview-foot">
            {details(enlarged)}
            {actions(enlarged)}
            <button title={t('关闭', 'Close')} onClick={() => setPreview(undefined)}>
              <X size={18} />
            </button>
          </div>
          {message && <small role="status">{message}</small>}
          {failure && <small role="alert">{failure}</small>}
        </Modal>
      )}
      {prompt && (
        <Confirm
          prompt={prompt}
          close={() => setPrompt(undefined)}
          accept={(change) => {
            setPrompt(undefined)
            void update(change)
          }}
        />
      )}
      {message && !enlarged && (
        <div className="toast" role="status">
          <Check size={16} />
          {message}
        </div>
      )}
    </main>
  )
}
