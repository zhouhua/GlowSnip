export type Point = [number, number]
export type Region = { x: number; y: number; w: number; h: number }
export type Surface = { width: number; height: number }
export const clamp = (v: number, min: number, max: number) => Math.min(Math.max(v, min), max)
export const full = ({ width, height }: Surface): Region => ({ x: 0, y: 0, w: width, h: height })
export const contains = (r: Region, [x, y]: Point) =>
  x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
export function toPixel([x, y]: Point, view: Region, image: Surface): Point {
  return [
    clamp(Math.round(((x - view.x) * image.width) / view.w), 0, image.width),
    clamp(Math.round(((y - view.y) * image.height) / view.h), 0, image.height),
  ]
}
export function region([x, y]: Point, [a, b]: Point): Region {
  return { x: Math.min(x, a), y: Math.min(y, b), w: Math.abs(x - a), h: Math.abs(y - b) }
}
export function move(r: Region, dx: number, dy: number, s: Surface): Region {
  return { ...r, x: clamp(r.x + dx, 0, s.width - r.w), y: clamp(r.y + dy, 0, s.height - r.h) }
}
export function resize(r: Region, side: string, [a, b]: Point): Region {
  const x = side.includes('w') ? Math.min(r.x + r.w - 1, a) : r.x
  const y = side.includes('n') ? Math.min(r.y + r.h - 1, b) : r.y
  return {
    x,
    y,
    w: side.includes('e') ? Math.max(1, a - x) : r.x + r.w - x,
    h: side.includes('s') ? Math.max(1, b - y) : r.y + r.h - y,
  }
}
export function lensView(base: Region, zoom: number, panX: number, panY: number): Region {
  return {
    x: base.x + panX,
    y: base.y + panY,
    w: base.w * zoom,
    h: base.h * zoom,
  }
}

export function zoomLens(
  base: Region,
  zoom: number,
  panX: number,
  panY: number,
  cx: number,
  cy: number,
  factor: number,
) {
  const view = lensView(base, zoom, panX, panY)
  const next = clamp(zoom * factor, 0.25, 8)
  const px = view.w === 0 ? 0.5 : (cx - view.x) / view.w
  const py = view.h === 0 ? 0.5 : (cy - view.y) / view.h
  return {
    zoom: next,
    x: cx - px * base.w * next - base.x,
    y: cy - py * base.h * next - base.y,
  }
}

export function edgeSides(
  r: Region,
  view: { x: number; y: number; w: number; h: number },
  pad = 24,
) {
  return {
    n: r.y - pad < view.y,
    s: r.y + r.h + pad > view.y + view.h,
    w: r.x - pad < view.x,
    e: r.x + r.w + pad > view.x + view.w,
  }
}
export function fit(
  { width, height }: Surface,
  w: number,
  h: number,
  screen: boolean,
  pin = false,
): Region {
  if (screen) return { x: 0, y: 0, w, h }
  const scale = Math.min(pin ? 1 : Infinity, (w - 48) / width, (h - 144) / height)
  return {
    x: (w - width * scale) / 2,
    y: (h - height * scale - (pin ? 96 : 0)) / 2,
    w: width * scale,
    h: height * scale,
  }
}
// 14 actions, two dividers, 6px gaps and 8px horizontal padding.
export const toolbarWidth = 14 * 32 + 2 * 7 + 15 * 6 + 16
export function position(r: Region, w: number, h: number, panel: boolean, pin = false) {
  const top = r.y + r.h + 8
  const space = panel ? 96 : 44
  const above = top + space > h && (r.y >= space + 8 || (top + 44 > h && r.y >= 52))
  const y = above ? r.y - 52 : top + 44 <= h ? top : Math.max(0, h - 52)
  const width = w < 576 ? 509 - (pin ? 70 : 0) : toolbarWidth - (pin ? 76 : 0)
  return {
    left: clamp(r.x + r.w - width, 4, Math.max(4, w - width - 4)),
    top: y,
    panelTop: panel && (above || y + 96 > h) && y >= 52 ? -52 : 52,
  }
}
