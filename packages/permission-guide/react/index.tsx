import { useEffect, useMemo, useSyncExternalStore, type ReactNode } from 'react'
import { createPermissionController, type PermissionAdapter } from './controller'
import './permission.css'

export type { PermissionAdapter, PermissionStatus } from './controller'

/** Pass a stable adapter (or null on an unsupported platform). */
export function usePermissionGuide(adapter: PermissionAdapter | null) {
  const controller = useMemo(() => createPermissionController(adapter), [adapter])
  const state = useSyncExternalStore(
    controller.subscribe,
    controller.getSnapshot,
    controller.getSnapshot,
  )
  useEffect(() => {
    if (!adapter) return
    window.addEventListener('focus', controller.refresh)
    return () => window.removeEventListener('focus', controller.refresh)
  }, [adapter, controller])
  return { ...state, refresh: controller.refresh, open: controller.open }
}

type Props = {
  guide: ReturnType<typeof usePermissionGuide>
  label: string
  locale: 'zh' | 'en'
  icon?: ReactNode
  actionIcon?: ReactNode
  className?: string
}
export function PermissionRow({ guide, label, locale, icon, actionIcon, className = '' }: Props) {
  if (guide.status === 'unsupported') return null
  const zh = locale === 'zh'
  const granted = guide.status === 'granted'
  const state = granted
    ? zh
      ? '已授权'
      : 'Allowed'
    : guide.status === 'unknown'
      ? zh
        ? '待检测'
        : 'Unknown'
      : zh
        ? '待授权'
        : 'Required'
  const action = granted ? (zh ? '管理权限' : 'Manage') : zh ? '去授权' : 'Grant access'
  return (
    <div className={'mpg-row ' + className}>
      {icon}
      <span>{label}</span>
      <small aria-live="polite" data-state={guide.status}>
        {state}
      </small>
      <button
        type="button"
        className="mpg-action"
        aria-label={label + ' · ' + action}
        disabled={guide.opening}
        onClick={guide.open}
      >
        {action}
        {actionIcon}
      </button>
    </div>
  )
}
