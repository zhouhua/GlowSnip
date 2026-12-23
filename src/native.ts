import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Region, Point } from './geometry'
import type { Output } from './exportSettings'
import type { PermissionAdapter, PermissionStatus } from '../packages/permission-guide/react'

export type Source = 'screen' | 'grid' | 'pin' | 'scroll'
export type ScrollState = {
  width: number
  height: number
  added: number
  phase: 'run' | 'still' | 'unsure' | 'ready'
  axis: '' | 'x' | 'y'
  forward: boolean
  guess: number
}
export type Meta = {
  id: number
  width: number
  height: number
  glow: boolean
  multi: boolean
  windows: Region[]
  contents?: Region[]
  source: Source
}
export type Tool =
  | 'line'
  | 'highlighter'
  | 'highlight'
  | 'loupe'
  | 'number'
  | 'squareNumber'
  | 'arrow'
  | 'box'
  | 'ellipse'
  | 'pen'
  | 'cover'
  | 'mosaic'
  | 'blur'
  | 'text'
export type TextLayer = { value: string; bold: boolean; background: number | null; raster: string }
export type Mark = {
  text?: TextLayer
  tool: Tool
  color: number
  weight: number
  points: Point[]
  breaks?: number[]
  fill?: number | null
}
export type Edit = { region: Region | null; marks: Mark[]; revision: number; redo: boolean }
export type OcrWord = { text: string; x: number; y: number; w: number; h: number }
export type OcrLine = { text: string; x: number; y: number; w: number; h: number; words?: OcrWord[] }
export type ScanCode = { kind: string; text: string; x: number; y: number; w: number; h: number }
export type Action =
  | { op: 'select'; value: Region }
  | { op: 'draw'; value: Mark }
  | { op: 'replace'; value: { index: number; mark: Mark } }
  | { op: 'delete'; value: number }
  | { op: 'undo' | 'redo' }

export type PinInfo = {
  width: number
  height: number
  edit: Edit | null
  zoom: number
  alpha: number
  top: boolean
  locked: boolean
  through: boolean
  folded: boolean
  revision: number
}
export type PinCommand =
  | {
      op:
        | 'info'
        | 'ready'
        | 'fold'
        | 'lock'
        | 'through'
        | 'close'
        | 'top'
        | 'edit'
        | 'discard'
        | 'hide'
        | 'star'
    }
  | { op: 'copy' | 'save'; output?: Output; quick?: boolean }
  | { op: 'drag'; shift: boolean }
  | { op: 'alpha'; value: number }
  | { op: 'zoom'; value: number; x: number; y: number }
  | { op: 'commit'; revision: number }
  | { op: 'turn'; clockwise: boolean }
  | { op: 'flip'; horizontal: boolean }

export type AiSession = {
  id: number
  created: number
  title: string
  favorite: boolean
  temporary: boolean
  history?: number
}
export type AiTurn = { role: 'user' | 'assistant'; text: string }
export type HistoryEntry = {
  id: number
  created: number
  width: number
  height: number
  bytes: number
  favorite: boolean
  title: string
  kind: 'copy' | 'save' | 'edit' | 'import'
  tags?: string[]
  ocr?: string
  source?: string
}
export type Policy = { enabled: boolean; days: number; mb: number; exclude?: string[] }
export type Catalog = { colors?: [number, boolean][]; policy: Policy; items: HistoryEntry[] }
export type PinCard = {
  key: number
  id: number | null
  closed: number | null
  hidden: boolean
  locked: boolean
  through: boolean
  folded: boolean
  top: boolean
  editing: boolean
  zoom: number
  alpha: number
  revision: number
  group: string
}
export type PinControl =
  | 'locate'
  | 'show'
  | 'hide'
  | 'lock'
  | 'through'
  | 'top'
  | 'fold'
  | 'close'
  | 'restore'
export type Batch = { type: 'star' | 'delete' } | { type: 'add' | 'remove'; tag: string }
export type Change =
  | { op: 'batch'; ids: number[]; action: Batch; dropAi?: boolean }
  | { op: 'list' | 'clear' }
  | { op: 'settings'; policy: Policy }
  | { op: 'favorite'; id: number; value: boolean }
  | { op: 'rename'; id: number; title: string }
  | { op: 'delete'; id: number; dropAi?: boolean }
export const native = {
  onPins: (fn: () => void) => listen('pins-changed', fn),
  pins: () => invoke<PinCard[]>('pin_list'),
  pinPreview: (key: number) => invoke<ArrayBuffer>('pin_preview', { key }),
  pinControl: (key: number, action: PinControl) => invoke<void>('pin_control', { key, action }),
  pinGroup: (key: number, group: string) => invoke<void>('pin_group', { key, group }),
  importImage: (data: ArrayBuffer) => invoke<{ id: number; edit: Edit }>('import_image', data),
  draftOutput: (id: number, revision: number, save: boolean, output?: Output, quick = false) =>
    invoke<void>('draft_output', { id, revision, save, quick, output }),
  outputSize: (source: 'capture' | 'draft' | 'pin', id: number, revision: number, output: Output) =>
    invoke<number>('output_size', { source, id, revision, output }),
  exportMany: (ids: number[]) =>
    invoke<{ written: number; failed: number }>('export_many', { ids }),
  history: (change: Change) => invoke<Catalog>('history', { change }),
  historyTexts: (ids: number[]) =>
    invoke<{ id: number; title: string; text: string }[]>('history_texts', { ids }),
  saveTable: (rows: string[][]) => invoke<void>('save_table', { rows }),
  onHistory: (fn: () => void) => listen('history-changed', fn),
  historyImage: (id: number, thumbnail: boolean) =>
    invoke<ArrayBuffer>('history_image', { id, thumbnail }),
  historyDrag: (id: number) => invoke<void>('history_drag', { id }),
  openLink: (url: string) => invoke<void>('open_link', { url }),
  openPath: (path: string) => invoke<void>('open_path', { path }),
  onContents: (fn: () => void) => listen('contents-ready', fn),
  historyOutput: (id: number, action: 'copy' | 'save' | 'pin') =>
    invoke<void>('history_output', { id, action }),
  historyBegin: (id: number) => invoke<{ id: number; edit: Edit }>('history_begin', { id }),
  historyPixels: (id: number) => invoke<ArrayBuffer>('history_pixels', { id }),
  historyFinish: (id: number, revision?: number) =>
    invoke<void>('history_finish', { id, revision: revision ?? null }),
  pin: (id: number, revision: number) => invoke<void>('pin_capture', { id, revision }),
  pinAction: (id: number, command: PinCommand) => invoke<PinInfo>('pin_action', { id, command }),
  pinPixels: (id: number) => invoke<ArrayBuffer>('pin_pixels', { id }),
  available: isTauri(),
  start: (glow: boolean, picker = false, intent = '') =>
    invoke<void>('begin', intent ? { glow, picker, intent } : { glow, picker }),
  captureIntent: () => invoke<string>('capture_intent'),
  lastSource: () => invoke<string>('last_source'),
  onDelay: (fn: () => void) => listen('delay', fn),
  onPage: (fn: (page: string) => void) => listen<string>('page', (event) => fn(event.payload)),
  pick: (id: number, x: number, y: number, mode: number) =>
    invoke<void>('pick', { id, x, y, mode }),
  palette: (c: number, mode: number, action: string) =>
    invoke<void>('palette', { c, mode, action }),
  screenRecording: {
    status: () => invoke<PermissionStatus>('permission_status'),
    openSettings: () => invoke<PermissionStatus>('guide_permission'),
  } satisfies PermissionAdapter,
  hotkey: (key: string) => invoke<void>('hotkey', { key }),
  extraHotkey: (kind: 'record' | 'ocr' | 'translate' | 'picker' | 'delay', key: string) =>
    invoke<void>('extra_hotkey', { kind, key }),
  saveText: (text: string, markdown: boolean) => invoke<void>('save_text', { text, markdown }),
  listen: (
    start: () => void,
    pick: () => void,
    fail: (e: string) => void,
    intent?: (kind: string) => void,
  ) =>
    Promise.all([
      listen('capture', start),
      listen('picker', pick),
      listen<string>('failure', (e) => fail(e.payload)),
      listen('capture-record', () => intent?.('record')),
      listen('capture-ocr', () => intent?.('ocr')),
      listen('capture-translate', () => intent?.('translate')),
    ]),
  loadFailed: (id: number) => invoke<void>('load_failed', { id }),
  meta: (id: number) => invoke<Meta>('metadata', { id }),
  pixels: (id: number) => invoke<ArrayBuffer>('pixels', { id }),
  glowOverlay: (id: number, width: number, height: number, pad: number, time: number) =>
    invoke<ArrayBuffer>('glow_overlay', { id, width, height, pad, time }),
  activateScreen: (id: number, claim: boolean) => invoke<void>('activate_screen', { id, claim }),
  reveal: (id: number) => invoke<void>('reveal', { id }),
  edit: (id: number, revision: number, action: Action) =>
    invoke<Edit>('edit', { id, revision, action }),
  export: (id: number, revision: number, save: boolean, output?: Output, quick = false) =>
    invoke<void>('export', { id, revision, save, quick, output }),
  recognize: (source: 'capture' | 'draft' | 'pin', id: number, revision: number) =>
    invoke<OcrLine[]>('recognize', { source, id, revision }),
  scanCodes: (source: 'capture' | 'draft' | 'pin', id: number, revision: number) =>
    invoke<ScanCode[]>('scan_codes', { source, id, revision }),
  smokeMode: () => invoke<boolean>('smoke_mode'),
  autostartGet: () => invoke<boolean>('autostart_get'),
  autostartSet: (enabled: boolean) => invoke<boolean>('autostart_set', { enabled }),
  copyText: (text: string) => invoke<void>('copy_text', { text }),
  translateConfig: () =>
    invoke<{
      url: string
      source: string
      target: string
      has_key: boolean
      active: string
      origin: string
      profiles: { id: string; name: string; url: string; has_key: boolean }[]
    }>('translate_config'),
  translateSave: (url: string, source: string, target: string, key: string | null) =>
    invoke<void>('translate_save', { url, source, target, key }),
  translateSelect: (id: string) => invoke<void>('translate_select', { id }),
  translateAdd: (name: string) => invoke<string>('translate_add', { name }),
  translateRemove: (id: string) => invoke<void>('translate_remove', { id }),
  translateText: (source: 'capture' | 'draft' | 'pin', id: number, revision: number) =>
    invoke<{ source: string; translated: string }>('translate_text', { source, id, revision }),
  translateOutput: (
    source: 'capture' | 'draft' | 'pin',
    id: number,
    revision: number,
    text: string,
    pin: boolean,
  ) => invoke<void>('translate_output', { source, id, revision, text, pin }),
  accountStatus: () =>
    invoke<{
      logged_in: boolean
      email: string
      origin: string
      purchased: number
      daily: number
      goodwill: number
      ask_cost: number
      translate_cost: number
    }>('account_status'),
  accountEmail: (email: string) => invoke<void>('account_email', { email }),
  accountLogin: (email: string, code: string) =>
    invoke<{
      logged_in: boolean
      email: string
      origin: string
      purchased: number
      daily: number
      goodwill: number
      ask_cost: number
      translate_cost: number
    }>('account_login', { email, code }),
  accountLogout: () =>
    invoke<{
      logged_in: boolean
      email: string
      origin: string
      purchased: number
      daily: number
      goodwill: number
      ask_cost: number
      translate_cost: number
    }>('account_logout'),
  accountCatalog: () =>
    invoke<{ sku: string; kind: string; price_fen: number; credits: number; months: number }[]>(
      'account_catalog',
    ),
  accountCheckout: (sku: string) => invoke<string>('account_checkout', { sku }),
  accountLedger: () =>
    invoke<{
      entries: { id: string; delta: number; reason: string; app?: string | null; created_at: string }[]
      orders: { id: string; sku: string; amount_fen: number; status: string; created_at: string }[]
    }>('account_ledger'),
  aiConfig: () =>
    invoke<{
      url: string
      model: string
      has_key: boolean
      active: string
      origin: string
      profiles: { id: string; name: string; url: string; model: string; has_key: boolean }[]
    }>('ai_config'),
  aiSave: (url: string, model: string, key: string | null) =>
    invoke<void>('ai_save', { url, model, key }),
  aiSelect: (id: string) => invoke<void>('ai_select', { id }),
  aiAdd: (name: string) => invoke<string>('ai_add', { name }),
  aiRemove: (id: string) => invoke<void>('ai_remove', { id }),
  aiStop: () => invoke<void>('ai_stop'),
  aiAsk: (
    source: 'capture' | 'draft' | 'pin' | 'session',
    id: number,
    revision: number,
    prompt: string,
    session: number | null,
    temporary: boolean,
    token: number,
    regenerate: boolean,
  ) =>
    invoke<{ session: number; text: string }>('ai_ask', {
      ask: { source, id, revision, prompt, session, temporary, token, regenerate },
    }),
  aiTest: () => invoke<string>('ai_test'),
  aiList: (query = '') => invoke<AiSession[]>('ai_list', { query }),
  aiGet: (id: number) => invoke<[AiSession, AiTurn[], number[]]>('ai_get', { id }),
  aiRename: (id: number, title: string) => invoke<void>('ai_rename', { id, title }),
  aiStar: (id: number, favorite: boolean) => invoke<void>('ai_star', { id, favorite }),
  aiDelete: (id: number) => invoke<void>('ai_delete', { id }),
  aiExport: (id: number) => invoke<void>('ai_export', { id }),
  onAiDelta: (fn: (token: number, text: string) => void) =>
    listen<{ token: number; text: string }>('ai-delta', (event) => fn(event.payload.token, event.payload.text)),
  scrollBegin: (id: number, revision: number) => invoke<ScrollState>('scroll_begin', { id, revision }),
  scrollStep: (id: number, forward: boolean) => invoke<ScrollState>('scroll_step', { id, forward }),
  scrollHold: (id: number) => invoke<ScrollState>('scroll_hold', { id }),
  scrollApply: (id: number, forward: boolean, shift: number) =>
    invoke<ScrollState>('scroll_apply', { id, forward, shift }),
  scrollUndo: (id: number) => invoke<ScrollState>('scroll_undo', { id }),
  scrollFinish: (id: number) => invoke<Edit>('scroll_finish', { id }),
  scrollOutput: (id: number, pdf: boolean) => invoke<void>('scroll_output', { id, pdf }),
  scrollSlices: (id: number) => invoke<number>('scroll_slices', { id }),
  scrollCancel: (id: number) => invoke<void>('scroll_cancel', { id }),
  recordStart: (
    id: number,
    revision: number,
    cursor: boolean,
    cursorStyle: 'system' | 'ring' | 'arrow',
    format: 'mp4' | 'gif',
    zoom: number,
    clicks: boolean,
    spotlight: boolean,
    trail: boolean,
    keys: boolean,
    keyPos: 'bottom' | 'top',
    inset: boolean,
    system: boolean,
    mic: boolean,
    scale: number,
    quality: number,
  ) =>
    invoke<string>('record_start', {
      id,
      revision,
      opts: {
        cursor,
        cursor_style: cursorStyle,
        format,
        zoom,
        clicks,
        spotlight,
        trail,
        keys,
        key_pos: keyPos,
        inset,
        system,
        mic,
        scale,
        quality,
      },
    }),
  recordPause: () => invoke<void>('record_pause'),
  recordResume: () => invoke<void>('record_resume'),
  recordStop: () => invoke<string>('record_stop'),
  recordCancel: () => invoke<void>('record_cancel'),
  recordShow: (path: string) => invoke<void>('record_show', { path }),
  recordFolder: (path: string) => invoke<void>('record_folder', { path }),
  recordDelete: (path: string) => invoke<void>('record_delete', { path }),
  recordCopy: (path: string) => invoke<void>('record_copy', { path }),
  recordSave: (path: string) => invoke<void>('record_save', { path }),
  recordPreview: (path: string) => invoke<ArrayBuffer>('record_preview', { path }),
  recordInkOpen: (id: number) => invoke<void>('record_ink_open', { id }),
  recordInkClose: () => invoke<void>('record_ink_close'),
  recordInk: (marks: Mark[]) => invoke<void>('record_ink', { marks }),
  recordInkPersist: (persist: boolean) => invoke<void>('record_ink_persist', { persist }),
  recordLaser: (x: number, y: number) => invoke<void>('record_laser', { x, y }),
  recordMic: (on: boolean) => invoke<void>('record_mic', { on }),
  cancel: (id: number) => invoke<void>('cancel', { id }),
  updateConfig: () =>
    invoke<{
      auto: boolean
      skip: string
      current: string
      latest: string
      url: string
      notes: string
      newer: boolean
      install: string
      command: string
    }>('update_config'),
  updateSave: (auto: boolean) =>
    invoke<{
      auto: boolean
      skip: string
      current: string
      latest: string
      url: string
      notes: string
      newer: boolean
      install: string
      command: string
    }>('update_save', { auto }),
  updateCheck: () =>
    invoke<{
      auto: boolean
      skip: string
      current: string
      latest: string
      url: string
      notes: string
      newer: boolean
      install: string
      command: string
    }>('update_check'),
  updateSkip: (version: string) =>
    invoke<{
      auto: boolean
      skip: string
      current: string
      latest: string
      url: string
      notes: string
      newer: boolean
      install: string
      command: string
    }>('update_skip', { version }),
  onUpdate: (
    fn: (status: {
      auto: boolean
      skip: string
      current: string
      latest: string
      url: string
      notes: string
      newer: boolean
      install: string
      command: string
    }) => void,
  ) =>
    listen<{
      auto: boolean
      skip: string
      current: string
      latest: string
      url: string
      notes: string
      newer: boolean
      install: string
      command: string
    }>('update-available', (event) => fn(event.payload)),
  mcpConfig: () =>
    invoke<{ enabled: boolean; running: boolean; port: number; token: string }>('mcp_config'),
  mcpSave: (enabled: boolean, port: number) =>
    invoke<{ enabled: boolean; running: boolean; port: number; token: string }>('mcp_save', {
      enabled,
      port,
    }),
  mcpRotate: () => invoke<{ enabled: boolean; running: boolean; port: number; token: string }>('mcp_rotate'),
}
