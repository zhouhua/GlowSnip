type KeyInput = Pick<
  KeyboardEvent,
  'code' | 'ctrlKey' | 'shiftKey' | 'metaKey' | 'altKey' | 'isComposing' | 'repeat'
>
export const defaultShortcut = (mac: boolean) => (mac ? 'Super' : 'Control') + '+Shift+KeyA'
export function storedShortcut(mac: boolean, stored: string | null, oldKey: string | null) {
  if (stored !== null) return stored
  return defaultShortcut(mac).slice(0, -1) + (oldKey && /^[ASGX]$/.test(oldKey) ? oldKey : 'A')
}
export function recordShortcut(e: KeyInput) {
  if (e.repeat || e.isComposing || !e.code || /^(Meta|Shift|Alt|Control)(Left|Right)$/.test(e.code))
    return null
  return [
    e.ctrlKey && 'Control',
    e.altKey && 'Alt',
    e.shiftKey && 'Shift',
    e.metaKey && 'Super',
    e.code,
  ]
    .filter(Boolean)
    .join('+')
}
export const labels = (key: string, mac: boolean) => {
  const map: Record<string, string> = {
    Super: mac ? '⌘' : 'Win',
    Control: mac ? '⌃' : 'Ctrl',
    Shift: mac ? '⇧' : 'Shift',
    Alt: mac ? '⌥' : 'Alt',
    ArrowUp: '↑',
    ArrowDown: '↓',
    ArrowLeft: '←',
    ArrowRight: '→',
    Period: '.',
    Comma: ',',
    Slash: '/',
    Backquote: '`',
    Minus: '-',
    Equal: '=',
    BracketLeft: '[',
    BracketRight: ']',
    Backslash: '\\',
    Quote: "'",
    Semicolon: ';',
  }
  return key.split('+').map((k) => map[k] ?? k.replace(/^(Key|Digit)/, ''))
}
