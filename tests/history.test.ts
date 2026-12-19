import { expect, it } from 'vitest'
import { groups, dayKey } from '../src/history'
import type { HistoryEntry } from '../src/native'
const a: HistoryEntry = {
  id: 1,
  created: +new Date(2026, 2, 1, 0, 10),
  width: 1024,
  height: 768,
  bytes: 42,
  title: '计划 Draft',
  favorite: false,
  kind: 'copy',
}
const b: HistoryEntry = {
  ...a,
  id: 2,
  created: +new Date(2026, 1, 28, 23, 59),
  favorite: true,
  title: '',
  kind: 'save',
}
it('groups by local calendar day across midnight', () => {
  expect([...groups([a, b], false, '', '', '截图').keys()]).toEqual(['2026-03-01', '2026-02-28'])
})
it('combines type and favorite filters with title, date or resolution', () => {
  expect(groups([a, b], true, '1024×768', 'save', '截图').get(dayKey(b.created))).toEqual([b])
  expect(groups([a, b], false, 'DRAFT', 'copy', '截图').get(dayKey(a.created))).toEqual([a])
  expect(groups([a, b], true, '03-01', '', '截图').size).toBe(0)
  expect(groups([b], true, '截图 23:59', '', '截图').get(dayKey(b.created))).toEqual([b])
})
it('applies an exact tag filter and also searches partial tag names', () => {
  const tagged = { ...a, tags: ['项目评审', '本周'] }
  expect(groups([tagged, b], false, '评审', '', '截图', '本周').get(dayKey(a.created))).toEqual([
    tagged,
  ])
  expect(groups([tagged, b], false, '', '', '截图', '项目').size).toBe(0)
  expect(groups([tagged, b], false, '', '', '截图', '本周').size).toBe(1)
})
it('matches recognized image text without requiring a title', () => {
  const indexed = { ...a, title: '', ocr: '会议纪要 第三稿' }
  expect(groups([indexed, b], false, '纪要', '', '截图').get(dayKey(a.created))).toEqual([indexed])
  expect(groups([indexed, b], false, '第三稿', 'save', '截图').size).toBe(0)
})
it('filters by the recorded source app and still searches that name', () => {
  const fromChat = { ...a, source: 'ChatApp' }
  const fromMail = { ...b, source: 'MailApp' }
  expect(groups([fromChat, fromMail], false, '', '', '截图', '', 'ChatApp').get(dayKey(a.created))).toEqual([
    fromChat,
  ])
  expect(groups([fromChat, fromMail], false, 'mailapp', '', '截图').get(dayKey(b.created))).toEqual([
    fromMail,
  ])
  expect(groups([fromChat, fromMail], false, '', '', '截图', '', 'Other').size).toBe(0)
})
