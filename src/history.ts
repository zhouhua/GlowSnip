import type { HistoryEntry } from './native'

export const dayKey = (time: number) => {
  const d = new Date(time)
  return [
    d.getFullYear(),
    String(d.getMonth() + 1).padStart(2, '0'),
    String(d.getDate()).padStart(2, '0'),
  ].join('-')
}
export const clock = (time: number) => new Date(time).toTimeString().slice(0, 8)
export function groups(
  entries: HistoryEntry[],
  favorites: boolean,
  query: string,
  kind: string,
  fallback: string,
  tag = '',
  source = '',
) {
  const result = new Map<string, HistoryEntry[]>()
  const needle = query
    .trim()
    .toLowerCase()
    .replace(/(\d)\s*[×x]\s*(?=\d)/g, '$1x')
  for (const item of entries) {
    if ((favorites && !item.favorite) || (kind && kind !== item.kind)) continue
    if (tag && !item.tags?.includes(tag)) continue
    if (source && (item.source ?? '') !== source) continue
    const date = dayKey(item.created)
    const text = [
      item.title || fallback + ' ' + clock(item.created),
      ...(item.tags ?? []),
      date,
      clock(item.created),
      item.width + 'x' + item.height,
      item.ocr ?? '',
      item.source ?? '',
    ]
      .join(' ')
      .toLowerCase()
    if (!text.includes(needle)) continue
    const section = result.get(date) ?? []
    section.push(item)
    result.set(date, section)
  }
  return result
}
