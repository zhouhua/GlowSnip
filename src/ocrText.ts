export type TokenKind = 'url' | 'email' | 'phone'
export type TextToken = { kind: TokenKind; value: string }

const url = /https?:\/\/[^\s<>"']+/gi
const email = /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g
const phone = /(?:\+\d[\d\s().-]{6,}\d|\d[\d\s().-]{6,}\d)/g

function clean(value: string) {
  return value.replace(/[.,;:!?)]+$/g, '')
}

function digits(value: string) {
  return value.replace(/\D/g, '').length
}

// URLs and mail are taken first so a number inside a link is not listed again.
export function findTokens(text: string): TextToken[] {
  const found: TextToken[] = []
  const seen = new Set<string>()
  const take = (kind: TokenKind, value: string) => {
    const next = clean(value)
    const key = kind + ':' + next
    if (!next || seen.has(key)) return
    seen.add(key)
    found.push({ kind, value: next })
  }
  for (const match of text.matchAll(url)) take('url', match[0])
  for (const match of text.matchAll(email)) take('email', match[0])
  const covered = found.map((token) => token.value)
  for (const match of text.matchAll(phone)) {
    if (digits(match[0]) < 7) continue
    if (covered.some((value) => value.includes(clean(match[0])))) continue
    take('phone', match[0])
  }
  return found
}
