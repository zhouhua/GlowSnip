import { expect, it } from 'vitest'
import { storedShortcut, recordShortcut, labels } from '../src/shortcut'
const e = {
  ctrlKey: true,
  shiftKey: false,
  metaKey: true,
  altKey: true,
  code: 'Digit7',
  repeat: false,
  isComposing: false,
}
it('records physical codes and ignores partial and repeated combinations', () => {
  expect(recordShortcut(e)).toBe('Control+Alt+Super+Digit7')
  expect(recordShortcut({ ...e, code: 'MetaRight' })).toBeNull()
  expect(recordShortcut({ ...e, repeat: true })).toBeNull()
  expect(recordShortcut({ ...e, code: 'F9', metaKey: false, ctrlKey: false, altKey: false })).toBe(
    'F9',
  )
  expect(labels('Control+Alt+Super+Digit7', true)).toEqual(['⌃', '⌥', '⌘', '7'])
})
it('migrates v0.1.0 preferences but respects a cleared or custom binding', () => {
  expect(storedShortcut(true, null, 'S')).toBe('Super+Shift+KeyS')
  expect(storedShortcut(false, null, null)).toBe('Control+Shift+KeyA')
  expect(storedShortcut(false, '', 'A')).toBe('')
  expect(storedShortcut(true, 'Alt+F7', 'A')).toBe('Alt+F7')
})
