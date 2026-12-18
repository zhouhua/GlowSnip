import { afterEach, expect, it, vi } from 'vitest'
import { createPermissionController, type PermissionStatus } from '../react/controller'

afterEach(() => vi.useRealTimers())

it('ignores an old probe and stops polling when the user dismisses the helper', async () => {
  vi.useFakeTimers()
  let complete!: (value: PermissionStatus) => void
  const old = new Promise<PermissionStatus>((resolve) => {
    complete = resolve
  })
  const status = vi
    .fn<() => Promise<PermissionStatus>>()
    .mockReturnValueOnce(old)
    .mockResolvedValue('required')
  const c = createPermissionController({ status, openSettings: async () => 'guiding' })
  const unsubscribe = c.subscribe(() => {})
  await c.open()
  complete('required')
  await vi.advanceTimersByTimeAsync(0)
  expect(c.getSnapshot().status).toBe('guiding')
  await vi.advanceTimersByTimeAsync(1500)
  expect(c.getSnapshot().status).toBe('required')
  expect(vi.getTimerCount()).toBe(0)
  unsubscribe()
})

it('only opens settings on demand, coalesces double clicks and observes a grant', async () => {
  vi.useFakeTimers()
  const openSettings = vi.fn<() => Promise<PermissionStatus>>().mockResolvedValue('guiding')
  const c = createPermissionController({ status: async () => 'granted', openSettings })
  const unsubscribe = c.subscribe(() => {})
  expect(openSettings).not.toHaveBeenCalled()
  await Promise.all([c.open(), c.open()])
  expect(openSettings).toHaveBeenCalledTimes(1)
  await vi.advanceTimersByTimeAsync(1500)
  expect(c.getSnapshot()).toEqual({ status: 'granted', opening: false, failed: false })
  expect(vi.getTimerCount()).toBe(0)
  unsubscribe()
})

it('does not deliver replies or restart timers after the last observer leaves', async () => {
  vi.useFakeTimers()
  const c = createPermissionController({
    status: async () => 'guiding',
    openSettings: async () => 'guiding',
  })
  const listener = vi.fn()
  const stop = c.subscribe(listener)
  const request = c.open()
  stop()
  listener.mockClear()
  await request
  expect(listener).not.toHaveBeenCalled()
  expect(vi.getTimerCount()).toBe(0)
  const stopAgain = c.subscribe(listener)
  await vi.advanceTimersByTimeAsync(0)
  expect(vi.getTimerCount()).toBe(1)
  stopAgain()
  expect(vi.getTimerCount()).toBe(0)
})

it('distinguishes an unavailable platform from a failed settings launch', async () => {
  expect(createPermissionController(null).getSnapshot().status).toBe('unsupported')
  const c = createPermissionController({
    status: async () => 'required',
    openSettings: async () => {
      throw Error('settings')
    },
  })
  const unsubscribe = c.subscribe(() => {})
  await c.open()
  expect(c.getSnapshot()).toEqual({ status: 'unknown', opening: false, failed: true })
  await c.refresh()
  expect(c.getSnapshot()).toEqual({ status: 'required', opening: false, failed: false })
  unsubscribe()
})

it('never reports a settings-launch failure merely because the initial check failed', async () => {
  const c = createPermissionController({
    status: async () => {
      throw Error('probe')
    },
    openSettings: async () => 'guiding',
  })
  const stop = c.subscribe(() => {})
  await c.refresh()
  expect(c.getSnapshot()).toEqual({ status: 'unknown', opening: false, failed: false })
  stop()
})
