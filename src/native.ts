import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Region, Point } from './geometry'
import type { PermissionAdapter, PermissionStatus } from '../packages/permission-guide/react'

export type Source = 'screen' | 'grid'
export type Meta = {
  id: number
  width: number
  height: number
  glow: boolean
  windows: Region[]
  source: Source
}
export type Tool =
  | 'line'
  | 'highlighter'
  | 'highlight'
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
}
export type Edit = { region: Region | null; marks: Mark[]; revision: number; redo: boolean }
export type Action =
  | { op: 'select'; value: Region }
  | { op: 'draw'; value: Mark }
  | { op: 'replace'; value: { index: number; mark: Mark } }
  | { op: 'delete'; value: number }
  | { op: 'undo' | 'redo' }

export const native = {
  available: isTauri(),
  start: (glow: boolean) => invoke<void>('begin', { glow }),
  screenRecording: {
    status: () => invoke<PermissionStatus>('permission_status'),
    openSettings: () => invoke<PermissionStatus>('guide_permission'),
  } satisfies PermissionAdapter,
  hotkey: (key: string) => invoke<void>('hotkey', { key }),
  listen: (start: () => void, fail: (e: string) => void) =>
    Promise.all([listen('capture', start), listen<string>('failure', (e) => fail(e.payload))]),
  loadFailed: (id: number) => invoke<void>('load_failed', { id }),
  meta: (id: number) => invoke<Meta>('metadata', { id }),
  pixels: (id: number) => invoke<ArrayBuffer>('pixels', { id }),
  reveal: (id: number) => invoke<void>('reveal', { id }),
  edit: (id: number, revision: number, action: Action) =>
    invoke<Edit>('edit', { id, revision, action }),
  export: (id: number, revision: number, save: boolean) =>
    invoke<void>('export', { id, revision, save }),
  cancel: (id: number) => invoke<void>('cancel', { id }),
}
