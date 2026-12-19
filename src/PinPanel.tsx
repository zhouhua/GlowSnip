import { useEffect, useRef, useState } from 'react'
import {
  Pin,
  PinOff,
  Eye,
  EyeOff,
  LockOpen,
  Lock,
  MousePointer2Off,
  MousePointer2,
  LocateFixed,
  RotateCcw,
  X,
  Minimize2,
  Expand,
  RefreshCw,
} from 'lucide-react'
import { native, type PinCard, type PinControl } from './native'
import { t, errorText } from './strings'
import { dayKey, clock } from './history'

import { Picture } from './LibraryDialogs'

export function PinPanel() {
  const [items, setItems] = useState<PinCard[]>([])
  const [recent, setRecent] = useState(false)
  const [group, setGroup] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const version = useRef(0)
  async function refresh() {
    const ticket = ++version.current
    try {
      const result = await native.pins()
      if (ticket === version.current) {
        setItems(result)
        setError('')
      }
    } catch (e) {
      if (ticket === version.current) setError(errorText(e))
    }
  }
  useEffect(() => {
    const change = () => void refresh()
    change()
    window.addEventListener('focus', change)
    const sub = native.onPins(change)
    return () => {
      version.current++
      window.removeEventListener('focus', change)
      void sub.then((stop) => stop())
    }
  }, [])
  async function control(key: number, action: PinControl) {
    if (busy) return
    setBusy(true)
    try {
      await native.pinControl(key, action)
      if (action === 'restore') setRecent(false)
      await refresh()
    } catch (e) {
      setError(errorText(e))
    } finally {
      setBusy(false)
    }
  }
  async function assign(key: number, next: string) {
    if (busy) return
    setBusy(true)
    try {
      await native.pinGroup(key, next)
      await refresh()
    } catch (e) {
      setError(errorText(e))
    } finally {
      setBusy(false)
    }
  }
  const closed = items.filter((i) => i.closed !== null)
  const open = items.filter((i) => i.closed === null)
  const names = [...new Set(items.map((i) => i.group).filter(Boolean))].sort()
  const pool = recent ? closed : open
  const shown = pool.filter((i) => !group || (group === '-' ? !i.group : i.group === group))
  return (
    <>
      <div className="pin-tabs">
        <button aria-pressed={!recent} onClick={() => setRecent(false)}>
          {t('正在使用', 'Open')} · {open.length}
        </button>
        <button aria-pressed={recent} onClick={() => setRecent(true)}>
          {t('最近关闭', 'Recently closed')} · {closed.length}
        </button>
        <button className="icon-btn" title={t('刷新', 'Refresh')} onClick={refresh}>
          <RefreshCw />
        </button>
      </div>
      <div className="pin-groups">
        <button aria-pressed={!group} onClick={() => setGroup('')}>
          {t('全部', 'All')}
        </button>
        <button aria-pressed={group === '-'} onClick={() => setGroup('-')}>
          {t('未分组', 'Ungrouped')}
        </button>
        {names.map((name) => (
          <button key={name} aria-pressed={group === name} onClick={() => setGroup(name)}>
            {name}
          </button>
        ))}
      </div>
      {error && (
        <div role="alert" className="library-error">
          {error}
        </div>
      )}
      {!shown.length ? (
        <div className="library-empty">
          <div className="empty-art">
            <Pin />
          </div>
          <h2>
            {pool.length
              ? t('这一组里没有贴图', 'No pins in this group')
              : recent
                ? t('没有最近关闭的贴图', 'No recently closed pins')
                : t('桌面上还没有贴图', 'No open pins')}
          </h2>
          <p>
            {recent
              ? t(
                  '开启保留后，最近关闭的贴图最多保存 7 天。',
                  'When enabled, recently closed pins are kept for up to 7 days.',
                )
              : t(
                  '框选后点击工具栏的图钉，或从历史记录贴到桌面。',
                  'Use the pin icon in the capture toolbar or history.',
                )}
          </p>
        </div>
      ) : (
        <div className="entry-scroll">
          <div className="pin-cards">
            {shown.map((item) => {
              const actions = [
                ['locate', LocateFixed, t('定位贴图', 'Locate')],
                [
                  item.hidden ? 'show' : 'hide',
                  item.hidden ? EyeOff : Eye,
                  item.hidden ? t('显示', 'Show') : t('隐藏', 'Hide'),
                ],
                [
                  'top',
                  item.top ? Pin : PinOff,
                  item.top ? t('取消置顶', 'Unpin') : t('置顶', 'Always on top'),
                ],
                [
                  'fold',
                  item.folded ? Expand : Minimize2,
                  item.folded ? t('展开', 'Expand') : t('折叠', 'Fold'),
                ],
                [
                  'lock',
                  item.locked ? Lock : LockOpen,
                  item.locked ? t('解锁', 'Unlock') : t('锁定', 'Lock'),
                ],
                [
                  'through',
                  item.through ? MousePointer2 : MousePointer2Off,
                  item.through
                    ? t('解除穿透', 'Disable click-through')
                    : t('鼠标穿透', 'Click-through'),
                ],
                ['close', X, t('关闭贴图', 'Close pin')],
              ] as const
              return (
                <article
                  key={item.key + '-' + item.revision}
                  onDoubleClick={() => control(item.key, recent ? 'restore' : 'locate')}
                >
                  <Picture item={item} />
                  <div className="entry-caption">
                    <div>
                      <strong>
                        {t('贴图', 'Pin')} {clock(Math.floor(item.key / 1000))}{' '}
                        {item.editing && t(' · 编辑中', ' · Editing')}
                        {item.hidden && t(' · 已隐藏', ' · Hidden')}
                      </strong>
                      <small>
                        {item.closed
                          ? dayKey(item.closed) + ' · ' + clock(item.closed)
                          : Math.round(item.zoom * 100) +
                            '% · ' +
                            t('不透明度 ', 'Opacity ') +
                            Math.round(item.alpha * 100) +
                            '%'}
                        {item.group ? ' · ' + item.group : ''}
                      </small>
                    </div>
                    {recent && (
                      <button
                        className="restore"
                        disabled={busy}
                        onClick={() => control(item.key, 'restore')}
                      >
                        <RotateCcw size={15} />
                        {t('恢复', 'Restore')}
                      </button>
                    )}
                  </div>
                  <label className="pin-group" onDoubleClick={(e) => e.stopPropagation()}>
                    {t('分组', 'Group')}
                    <input
                      key={item.key + ':' + item.group}
                      defaultValue={item.group}
                      maxLength={32}
                      disabled={busy || item.editing}
                      aria-label={t('分组', 'Group')}
                      onBlur={(e) => {
                        if (e.target.value.trim() !== item.group) void assign(item.key, e.target.value)
                      }}
                    />
                  </label>
                  {!recent && (
                    <div className="entry-actions" onDoubleClick={(e) => e.stopPropagation()}>
                      {actions.map(([op, Icon, label]) => (
                        <button
                          title={label}
                          aria-label={label}
                          key={op}
                          disabled={
                            busy ||
                            (item.editing && op !== 'locate') ||
                            (op === 'fold' && item.locked)
                          }
                          aria-pressed={
                            op === 'top'
                              ? item.top
                              : op === 'lock'
                                ? item.locked
                                : op === 'through'
                                  ? item.through
                                  : op === 'fold'
                                    ? item.folded
                                    : undefined
                          }
                          onClick={() => control(item.key, op)}
                        >
                          <Icon />
                        </button>
                      ))}
                    </div>
                  )}
                </article>
              )
            })}
          </div>
        </div>
      )}
    </>
  )
}
