export type PermissionStatus = 'unsupported' | 'required' | 'guiding' | 'granted'

export interface PermissionAdapter {
  status(): Promise<PermissionStatus>
  openSettings(): Promise<PermissionStatus>
}

type Snapshot = {
  status: PermissionStatus | 'unknown'
  opening: boolean
  failed: boolean
}

// A guide can outlive a React view. Query the native state again on remount.
export function createPermissionController(adapter: PermissionAdapter | null) {
  let snapshot: Snapshot = {
    status: adapter ? 'unknown' : 'unsupported',
    opening: false,
    failed: false,
  }
  const listeners = new Set<() => void>()
  let timer: ReturnType<typeof setTimeout> | undefined
  let version = 0
  function publish(next: Snapshot) {
    snapshot = next
    listeners.forEach((listener) => listener())
  }

  async function run(opening: boolean) {
    if (!adapter || !listeners.size || snapshot.opening) return
    const request = ++version
    clearTimeout(timer)
    if (opening) publish({ ...snapshot, opening: true, failed: false })
    try {
      const status = await (opening ? adapter.openSettings() : adapter.status())
      if (request !== version) return
      publish({ status, opening: false, failed: false })
      if (status === 'guiding' && request === version) timer = setTimeout(refresh, 1500)
    } catch {
      if (request !== version) return
      publish({ status: 'unknown', opening: false, failed: opening })
    }
  }
  function refresh() {
    return run(false)
  }
  return {
    refresh,
    open: () => run(true),
    getSnapshot: () => snapshot,
    subscribe(listener: () => void) {
      listeners.add(listener)
      if (listeners.size === 1) void refresh()
      return () => {
        listeners.delete(listener)
        if (listeners.size === 0) {
          version++
          clearTimeout(timer)
          snapshot = { ...snapshot, opening: false }
        }
      }
    },
  }
}
