import { CaptureActions } from './CaptureActions'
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
  Check,
  SquarePen,
  Images,
  ArrowRight,
  ImagePlus,
  Tags,
  ListChecks,
  CheckSquare,
  Square,
  Sparkles,
  ScanText,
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
import {
  type Prompt,
  Modal,
  TagDialog,
  Confirm,
  Picture,
  defaultName,
  titleOf,
} from './LibraryDialogs'
import { PinPanel } from './PinPanel'
import { AiPanel } from './AiPanel'
import { Editor } from './Editor'
import './library.css'

type Props = {
  pick: () => void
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
type Page = 'history' | 'favorites' | 'settings' | 'pins' | 'ai'
type Draft = { imported: boolean; id: number; edit: Edit; image: ImageData }
const names = {
  history: t('历史记录', 'History'),
  favorites: t('我的收藏', 'Favorites'),
  pins: t('贴图管理', 'Pins'),
  ai: t('AI 对话', 'AI chats'),
  settings: t('偏好设置', 'Preferences'),
}
const sourceNames = {
  copy: t('复制截图', 'Copied'),
  save: t('保存截图', 'Saved'),
  edit: t('编辑副本', 'Edited'),
  import: t('本地导入', 'Imported'),
}
const bytes = (n: number) =>
  n < 1000000 ? Math.ceil(n / 1000) + ' KB' : (n / 1000000).toFixed(1) + ' MB'
const initial: Catalog = { items: [], policy: { enabled: true, days: 7, mb: 500, exclude: [] } }

export function Library(props: Props) {
  const [page, setPage] = useState<Page>('history')
  const [catalog, setCatalog] = useState(initial)
  const [loaded, setLoaded] = useState(false)
  const [query, setQuery] = useState('')
  const [kind, setKind] = useState('')
  const [source, setSource] = useState('')
  const [list, setList] = useState(localStorage.libraryView === 'list')
  const [tag, setTag] = useState('')
  const [batch, setBatch] = useState<number[] | null>(null)
  const [tagging, setTagging] = useState<HistoryEntry[]>()
  const fileInput = useRef<HTMLInputElement>(null)
  const [dragging, setDragging] = useState(false)
  const [working, setWorking] = useState(false)
  const [selected, setSelected] = useState<number>()
  const [preview, setPreview] = useState<number>()
  const [prompt, setPrompt] = useState<Prompt>()
  const [message, setMessage] = useState('')
  const [failure, setFailure] = useState('')
  const [draft, setDraft] = useState<Draft>()
  const [texts, setTexts] = useState<string | null>(null)
  const [noted, setNoted] = useState(() => localStorage.historyNoted === '1')
  const dragFrom = useRef<{ id: number; x: number; y: number } | null>(null)
  const dragged = useRef(false)
  const pending = useRef(false)
  const serial = useRef(0)
  const search = useRef<HTMLInputElement>(null)
  const { items, policy } = catalog
  const favorites = items.filter((e) => e.favorite).length
  const usage = items.reduce((sum, e) => sum + (e.favorite ? 0 : e.bytes), 0)
  const allTags = [...new Set(items.flatMap((i) => i.tags ?? []))].sort((a, b) =>
    a.localeCompare(b),
  )
  const allSources = [...new Set(items.map((i) => i.source ?? '').filter(Boolean))].sort((a, b) =>
    a.localeCompare(b),
  )
  const browsing = page === 'history' || page === 'favorites'
  const sections = groups(items, page === 'favorites', query, kind, defaultName, tag, source)
  const visible = Array.from(sections.values()).flat()
  const checked = new Set(batch)
  const choices = visible.filter((item) => checked.has(item.id))
  const ordinary = choices.filter((item) => !item.favorite)
  function toggleItem(id: number) {
    setBatch((prev) => (prev?.includes(id) ? prev.filter((n) => n !== id) : [...(prev ?? []), id]))
  }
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
      setTag((old) => (next.items.some((i) => i.tags?.includes(old)) ? old : ''))
      if (change.op === 'batch') setBatch(null)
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
  useEffect(() => {
    if (!native.available) return
    const sub = native.onPage((next) => {
      if (next === 'history' || next === 'settings') changePage(next)
    })
    return () => {
      void sub.then((stop) => stop())
    }
  }, [])
  function changePage(next: Page) {
    setMessage('')
    setPage(next)
    setTag('')
    setBatch(null)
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
  async function exportBatch() {
    if (working || !choices.length) return
    setWorking(true)
    try {
      const report = await native.exportMany(choices.map((i) => i.id))
      const result = t('已导出 ' + report.written + ' 张', 'Exported ' + report.written)
      if (report.failed)
        setFailure(result + t('，失败 ' + report.failed + ' 张', ', failed ' + report.failed))
      else {
        setMessage(result)
        setBatch(null)
      }
    } catch (e) {
      if (e !== 'dismissed') setFailure(errorText(e))
    } finally {
      setWorking(false)
    }
  }
  async function edit(item: HistoryEntry | File) {
    if (pending.current) return
    pending.current = true
    let token: number | undefined
    try {
      if (item instanceof File && item.size > 64 * 1024 * 1024) throw 'largeImage'
      const active =
        item instanceof File
          ? await native.importImage(await item.arrayBuffer())
          : await native.historyBegin(item.id)
      token = active.id
      const raw = await native.historyPixels(active.id)
      const region = active.edit.region
      if (!region) throw 'format'
      const image = new ImageData(new Uint8ClampedArray(raw), region.w, region.h)
      setPreview(undefined)
      setDraft({ ...active, image, imported: item instanceof File })
      setFailure('')
    } catch (e) {
      if (token !== undefined) await native.historyFinish(token).catch(() => {})
      setFailure(errorText(e))
    } finally {
      pending.current = false
    }
  }
  useEffect(() => {
    if (draft || !native.available) return
    const blocked = () => !!document.querySelector('dialog[open]')
    const paste = (e: ClipboardEvent) => {
      if (
        blocked() ||
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement
      )
        return
      const file = e.clipboardData?.files[0]
      if (file) {
        e.preventDefault()
        void edit(file)
      }
    }
    const over = (e: DragEvent) => {
      e.preventDefault()
      if (!blocked() && e.dataTransfer?.types.includes('Files')) setDragging(true)
    }
    const leave = (e: DragEvent) => {
      if (!e.relatedTarget) setDragging(false)
    }
    const drop = (e: DragEvent) => {
      e.preventDefault()
      setDragging(false)
      if (blocked()) return
      const files = e.dataTransfer?.files
      if (files?.length === 1) void edit(files[0])
      else setFailure(t('请一次拖入一张 PNG 或 JPEG。', 'Drop one PNG or JPEG at a time.'))
    }
    window.addEventListener('paste', paste)
    window.addEventListener('dragover', over)
    window.addEventListener('dragleave', leave)
    window.addEventListener('drop', drop)
    return () => {
      window.removeEventListener('paste', paste)
      window.removeEventListener('dragover', over)
      window.removeEventListener('dragleave', leave)
      window.removeEventListener('drop', drop)
    }
  }, [draft])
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
        !browsing ||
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
      if (batch) {
        if (e.key === 'Escape') setBatch(null)
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') {
          e.preventDefault()
          setBatch(visible.map((i) => i.id))
        }
        return
      }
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
      <button title={t('管理标签', 'Manage tags')} onClick={() => setTagging([item])}>
        <Tags />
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
          {sourceNames[item.kind]}
          {item.source ? ' · ' + item.source : ''} · {item.width} × {item.height} ·{' '}
          {clock(item.created).slice(0, 5)}
        </small>
      </div>
      {!batch && star(item)}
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
          {draft.imported
            ? t(
                '导入图片 · 滚轮缩放，拖动平移。对勾存入历史，下载按钮另存 PNG',
                'Imported image · Wheel to zoom, drag to pan. Check to add to history or download as PNG',
              )
            : t(
                '编辑副本 · 滚轮缩放，拖动平移。完成后原记录仍保留，原图内容不会被这次修改替换',
                'Editing a copy · Wheel to zoom, drag to pan. The original stays unchanged after this edit',
              )}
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
        <CaptureActions
          colors={catalog.colors}
          busy={props.busy}
          start={props.start}
          pick={props.pick}
        />
        <input
          hidden
          type="file"
          accept="image/jpeg,image/png"
          ref={fileInput}
          onChange={(e) => {
            const file = e.target.files?.[0]
            e.target.value = ''
            if (file) void edit(file)
          }}
        />
        <button
          className="import-btn"
          title={t('打开、拖入或粘贴 PNG / JPEG', 'Open, drop or paste a PNG / JPEG')}
          disabled={!native.available}
          onClick={() => fileInput.current?.click()}
        >
          <ImagePlus size={17} />
          {t('导入图片', 'Open image')}
        </button>
        <nav>
          {(
            [
              ['history', History],
              ['favorites', Star],
              ['pins', Pin],
              ['ai', Sparkles],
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
              {key !== 'settings' && key !== 'pins' && key !== 'ai' && (
                <small>{key === 'history' ? items.length : favorites}</small>
              )}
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
          {browsing && (
            <>
              <label className="finder">
                <Search size={16} />
                <input
                  ref={search}
                  type="search"
                  value={query}
                  placeholder={t('搜索截图、标签或图中文字', 'Search captures or image text')}
                  title={t(
                    '按标题、标签、日期、尺寸或图中文字搜索',
                    'Search by title, tag, date, size or image text',
                  )}
                  onChange={(e) => {
                    setQuery(e.target.value)
                    setBatch(null)
                  }}
                />
              </label>
              <select
                value={kind}
                onChange={(e) => {
                  setKind(e.target.value)
                  setBatch(null)
                }}
                aria-label={t('筛选类型', 'Filter captures')}
              >
                <option value="">{t('全部类型', 'All types')}</option>
                {Object.entries(sourceNames).map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </select>
              <select
                value={source}
                onChange={(e) => {
                  setSource(e.target.value)
                  setBatch(null)
                }}
                aria-label={t('筛选来源', 'Filter sources')}
              >
                <option value="">{t('全部来源', 'All sources')}</option>
                {allSources.map((value) => (
                  <option key={value} value={value}>
                    {value}
                  </option>
                ))}
              </select>
              <button
                className="icon-btn multi-select"
                title={t('批量选择', 'Select multiple')}
                aria-pressed={!!batch}
                disabled={!visible.length && !batch}
                onClick={() => setBatch(batch ? null : [])}
              >
                <ListChecks />
              </button>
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
        {browsing && allTags.length > 0 && (
          <div className="tag-filter">
            <Tags size={16} />
            {['', ...allTags].map((label) => (
              <button
                aria-pressed={tag === label}
                key={label}
                onClick={() => {
                  setBatch(null)
                  setTag(label)
                }}
              >
                {label || t('全部标签', 'All tags')}
              </button>
            ))}
          </div>
        )}
        {batch && (
          <div className="batch-bar">
            <button
              title={t('全选筛选结果', 'Select filtered results')}
              onClick={() =>
                setBatch(visible.length === choices.length ? [] : visible.map((i) => i.id))
              }
            >
              {visible.length > 0 && visible.length === choices.length ? (
                <CheckSquare />
              ) : (
                <Square />
              )}
              {t('已选', 'Selected')} {choices.length} / {visible.length}
            </button>
            <span />
            <button
              title={t('收藏所选', 'Favorite selected')}
              disabled={!ordinary.length || working}
              onClick={() =>
                update({ op: 'batch', ids: choices.map((i) => i.id), action: { type: 'star' } })
              }
            >
              <Star />
            </button>
            <button
              title={t('管理标签', 'Manage tags')}
              disabled={!choices.length || working}
              onClick={() => setTagging(choices)}
            >
              <Tags />
            </button>
            <button
              title={t('批量导出 PNG', 'Export selected PNGs')}
              disabled={!choices.length || working}
              onClick={exportBatch}
            >
              <Download />
            </button>
            <button
              title={t('识别所选文字', 'Recognize selected text')}
              disabled={!choices.length || working}
              onClick={() => {
                setWorking(true)
                const ids = choices.map((item) => item.id)
                void (async () => {
                  const rows = []
                  for (let i = 0; i < ids.length; i += 50)
                    rows.push(...(await native.historyTexts(ids.slice(i, i + 50))))
                  setTexts(
                    rows
                      .map((row) => (row.title ? row.title + '\n' : '') + (row.text || ''))
                      .join('\n\n'),
                  )
                })()
                  .catch((e) => setFailure(errorText(e)))
                  .finally(() => setWorking(false))
              }}
            >
              <ScanText />
            </button>
            <button
              title={t('删除所选普通记录', 'Delete non-favorites')}
              disabled={!ordinary.length || working}
              onClick={() =>
                setPrompt({ op: 'bulk', ids: ordinary.map((i) => i.id), count: ordinary.length })
              }
            >
              <Trash2 />
            </button>
            <button title={t('退出多选', 'Exit selection')} onClick={() => setBatch(null)}>
              <X />
            </button>
          </div>
        )}
        {page === 'pins' ? (
          <PinPanel />
        ) : page === 'ai' ? (
          <AiPanel />
        ) : page === 'settings' ? (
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
              <div className="pref exclude-apps">
                <span>{t('这些应用的截图不写入历史', 'Skip history for these apps')}</span>
                <button
                  type="button"
                  onClick={() =>
                    void native.lastSource().then((app) => {
                      const name = app.trim()
                      const exclude = policy.exclude ?? []
                      if (!name || exclude.some((item) => item.toLowerCase() === name.toLowerCase()))
                        return
                      if (exclude.length >= 32) return
                      void update({
                        op: 'settings',
                        policy: { ...policy, exclude: [...exclude, name] },
                      })
                    })
                  }
                >
                  {t('排除上次来源', 'Exclude last source')}
                </button>
              </div>
              {(policy.exclude ?? []).map((app) => (
                <div className="pref" key={app}>
                  <span>{app}</span>
                  <button
                    type="button"
                    onClick={() =>
                      void update({
                        op: 'settings',
                        policy: {
                          ...policy,
                          exclude: (policy.exclude ?? []).filter((item) => item !== app),
                        },
                      })
                    }
                  >
                    {t('移除', 'Remove')}
                  </button>
                </div>
              ))}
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
              {page === 'favorites' ? <Star /> : query || kind || tag || source ? <Search /> : <Images />}
            </div>
            <h2>
              {!loaded && native.available
                ? t('读取中…', 'Loading…')
                : query || kind || tag || source
                  ? t('没有匹配的截图', 'No matches')
                  : page === 'favorites'
                    ? t('还没有收藏', 'No favorites yet')
                    : policy.enabled
                      ? t('还没有截图', 'No captures yet')
                      : t('历史记录已暂停', 'History paused')}
            </h2>
            <p>
              {query || kind || tag || source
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
            {query || kind || tag || source ? (
              <button
                onClick={() => {
                  setTag('')
                  setKind('')
                  setSource('')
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
            <div className="entry-scroll" key={page + kind + source + query}>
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
                        className={
                          (batch ? checked.has(item.id) : item.id === (list ? pick?.id : selected))
                            ? 'chosen'
                            : ''
                        }
                        onFocus={() => setSelected(item.id)}
                        onClick={() => {
                          if (dragged.current) {
                            dragged.current = false
                            return
                          }
                          batch ? toggleItem(item.id) : setSelected(item.id)
                        }}
                        onPointerDown={(e) => {
                          if (batch || e.button !== 0) return
                          dragFrom.current = { id: item.id, x: e.clientX, y: e.clientY }
                          dragged.current = false
                        }}
                        onPointerMove={(e) => {
                          const start = dragFrom.current
                          if (!start || dragged.current) return
                          if (Math.hypot(e.clientX - start.x, e.clientY - start.y) < 8) return
                          dragged.current = true
                          void native.historyDrag(start.id).catch((err) => {
                            if (String(err) !== 'denied') setFailure(errorText(err))
                          })
                        }}
                        onPointerUp={() => {
                          dragFrom.current = null
                        }}
                        onDoubleClick={() => !batch && edit(item)}
                        onKeyDown={(e) => {
                          if (batch && ['Enter', ' '].includes(e.key)) {
                            e.preventDefault()
                            toggleItem(item.id)
                          } else if (e.key === 'Enter' && e.target === e.currentTarget)
                            setPreview(item.id)
                        }}
                      >
                        <Picture item={item} />
                        {batch ? (
                          <span className="check-marker">
                            {checked.has(item.id) ? <CheckSquare /> : <Square />}
                          </span>
                        ) : (
                          !list && actions(item)
                        )}
                        {details(item)}
                        {!list && !!item.tags?.length && (
                          <div className="entry-tags">
                            {item.tags.map((tag) => (
                              <span key={tag}>{tag}</span>
                            ))}
                          </div>
                        )}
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
                {!batch && actions(pick)}
                <div className="entry-tags">
                  {pick.tags?.map((tag) => (
                    <span key={tag}>{tag}</span>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
      </section>
      {dragging && (
        <div className="drop-hint">
          <ImagePlus />
          {t('松开以编辑图片', 'Drop to edit')}
        </div>
      )}
      {props.children}
      {browsing && loaded && !noted && (
        <Modal
          close={() => {
            localStorage.historyNoted = '1'
            setNoted(true)
          }}
        >
          <h2>{t('历史与隐私', 'History and privacy')}</h2>
          <p>
            {t(
              '完成截图时，马赛克、模糊和实色遮挡会合并进画面。之后无法从历史、缩略图或贴图还原遮挡前的内容。打码前已经保存或发出的副本不会自动改变。',
              'When a capture finishes, mosaic, blur and solid covers are merged into the image. History, thumbnails and pins cannot restore the covered content. Copies saved or sent before covering are not changed automatically.',
            )}
          </p>
          <footer>
            <button
              className="primary"
              onClick={() => {
                localStorage.historyNoted = '1'
                setNoted(true)
              }}
            >
              {t('知道了', 'Got it')}
            </button>
          </footer>
        </Modal>
      )}
      {texts !== null && (
        <Modal close={() => setTexts(null)}>
          <h2>{t('识别文字', 'Recognized text')}</h2>
          <p>
            {t(
              '只读取已经合并遮挡的历史画面，文字留在本机。',
              'Only flattened history images are read, and the text stays on this device.',
            )}
          </p>
          <textarea
            className="history-ocr"
            value={texts}
            readOnly
            aria-label={t('识别结果', 'Recognized text')}
          />
          <footer>
            <button
              className="primary"
              disabled={!texts.trim()}
              onClick={() =>
                void native.copyText(texts).then(
                  () => setMessage(t('已复制文字', 'Text copied')),
                  (e) => {
                    if (String(e) !== 'denied') setFailure(errorText(e))
                  },
                )
              }
            >
              {t('复制文字', 'Copy text')}
            </button>
            <button onClick={() => setTexts(null)}>{t('关闭', 'Close')}</button>
          </footer>
        </Modal>
      )}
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
      {tagging && (
        <TagDialog
          items={tagging}
          all={allTags}
          close={() => setTagging(undefined)}
          apply={(action) => {
            setTagging(undefined)
            void update({ op: 'batch', ids: tagging.map((e) => e.id), action })
          }}
        />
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
