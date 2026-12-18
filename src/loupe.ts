import type { Region } from './geometry'

export const LOUPE_BORDER = 2

// Same integer mapping as annotation::loupe. The center of the lens stays put,
// and samples outside the current crop clamp to its edge so hidden pixels cannot reappear.
export function loupeSource(start: number, end: number, pixel: number, mag: number) {
  return Math.floor(((start + end) * (mag - 1) + 2 * pixel + 1) / (2 * mag))
}

export function renderLoupe(
  pixels: Uint8ClampedArray,
  crop: Region,
  lens: Region,
  mag: number,
  color: number,
) {
  const out = new Uint8ClampedArray(lens.w * lens.h * 4)
  const x0 = lens.x,
    y0 = lens.y,
    x1 = lens.x + lens.w,
    y1 = lens.y + lens.h
  const border = [(color >> 16) & 255, (color >> 8) & 255, color & 255, 255]
  const thin = lens.w <= LOUPE_BORDER * 2 || lens.h <= LOUPE_BORDER * 2
  for (let y = y0; y < y1; y++) {
    for (let x = x0; x < x1; x++) {
      const o = ((y - y0) * lens.w + (x - x0)) * 4
      const edge =
        thin ||
        x < x0 + LOUPE_BORDER ||
        y < y0 + LOUPE_BORDER ||
        x >= x1 - LOUPE_BORDER ||
        y >= y1 - LOUPE_BORDER
      if (edge) {
        out.set(border, o)
        continue
      }
      const sx = Math.min(
        crop.x + crop.w - 1,
        Math.max(crop.x, loupeSource(x0, x1, x, mag)),
      )
      const sy = Math.min(
        crop.y + crop.h - 1,
        Math.max(crop.y, loupeSource(y0, y1, y, mag)),
      )
      const i = ((sy - crop.y) * crop.w + (sx - crop.x)) * 4
      out[o] = pixels[i]
      out[o + 1] = pixels[i + 1]
      out[o + 2] = pixels[i + 2]
      out[o + 3] = pixels[i + 3]
    }
  }
  return out
}

export function paintLoupe(node: SVGImageElement, pixels: Uint8ClampedArray, crop: Region) {
  const lens = {
    x: Number(node.dataset.x),
    y: Number(node.dataset.y),
    w: Number(node.dataset.w),
    h: Number(node.dataset.h),
  }
  if (!lens.w || !lens.h) return
  const patch = renderLoupe(
    pixels,
    crop,
    lens,
    Number(node.dataset.mag),
    Number(node.dataset.color),
  )
  const board = document.createElement('canvas')
  board.width = lens.w
  board.height = lens.h
  board.getContext('2d')!.putImageData(new ImageData(patch, lens.w, lens.h), 0, 0)
  node.setAttribute('href', board.toDataURL())
}
