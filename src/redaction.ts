import { region, type Region } from './geometry'
import type { Mark, Tool } from './native'

export type Mask = 'mosaic' | 'blur' | 'cover'
export const isMask = (tool?: Tool): tool is Mask =>
  tool === 'mosaic' || tool === 'blur' || tool === 'cover'

// The native compositor uses the same integer grid and rounds after each blur pass.
export function mosaic({ data, width, height }: ImageData, size: number) {
  const cols = Math.max(1, Math.floor(width / size)),
    rows = Math.max(1, Math.floor(height / size))
  for (let j = 0; j < rows; j++) {
    const y = Math.floor((j * height) / rows),
      bottom = Math.floor(((j + 1) * height) / rows)
    for (let i = 0; i < cols; i++) {
      const x = Math.floor((i * width) / cols),
        right = Math.floor(((i + 1) * width) / cols)
      let red = 0,
        green = 0,
        blue = 0
      for (let b = y; b < bottom; b++) {
        for (let p = 4 * (b * width + x); p < 4 * (b * width + right); p += 4) {
          red += data[p]
          green += data[p + 1]
          blue += data[p + 2]
        }
      }
      const n = (bottom - y) * (right - x)
      red = Math.round(red / n)
      green = Math.round(green / n)
      blue = Math.round(blue / n)
      for (let b = y; b < bottom; b++) {
        for (let p = 4 * (b * width + x); p < 4 * (b * width + right); p += 4) {
          data[p] = red
          data[p + 1] = green
          data[p + 2] = blue
          data[p + 3] = 255
        }
      }
    }
  }
}

export function blur({ data, width, height }: ImageData, radius: number) {
  const line = new Uint8Array(Math.max(width, height))
  function pass(length: number, count: number, step: number, jump: number) {
    for (let n = 0; n < count; n++) {
      for (let c = 0; c < 3; c++) {
        const start = n * jump + c
        for (let i = 0; i < length; i++) line[i] = data[start + i * step]
        let sum = 0,
          lo = 0,
          hi = 0
        for (let i = 0; i < length; i++) {
          while (hi < length && hi <= i + radius) sum += line[hi++]
          if (i > radius) sum -= line[lo++]
          data[start + i * step] = Math.round(sum / (hi - lo))
        }
      }
    }
  }
  pass(width, height, 4, 4 * width)
  pass(height, width, 4 * width, 4)
  for (let i = 3; i < data.length; i += 4) data[i] = 255
}

export function clipped(mark: Mark, crop: Region) {
  const box = region(mark.points[0], mark.points[1])
  const x = Math.max(crop.x, box.x),
    y = Math.max(crop.y, box.y)
  const w = Math.min(crop.x + crop.w, box.x + box.w) - x
  const h = Math.min(crop.y + crop.h, box.y + box.h) - y
  return w > 0 && h > 0 ? { x, y, w, h } : null
}

// Draw in the backing canvas so the magnifier also samples the masked pixels.
// Restore only the touched rectangles before a subsequent edit or undo.
export function previewMasks(
  ctx: CanvasRenderingContext2D,
  source: ImageData,
  crop: Region,
  marks: Mark[],
  dragging: boolean,
) {
  const areas = marks.flatMap((mark) => {
    const area = clipped(mark, crop)
    return area ? [{ mark, ...area }] : []
  })
  function covers() {
    for (const { mark, x, y, w, h } of areas) {
      if (mark.tool !== 'cover') continue
      ctx.fillStyle = '#' + mark.color.toString(16).padStart(6, '0')
      ctx.fillRect(x, y, w, h)
    }
  }
  covers()
  let scratch: HTMLCanvasElement | undefined
  for (const { mark, x, y, w, h } of areas) {
    if (mark.tool === 'cover') continue
    const filter = mark.tool === 'mosaic' ? mosaic : blur
    // Bound the work per drag event. On release recompute from original pixels at 1:1.
    const step = dragging ? Math.max(1, Math.ceil(Math.sqrt((w * h) / 400000))) : 1
    if (step === 1) {
      const patch = ctx.getImageData(x, y, w, h)
      filter(patch, mark.weight)
      ctx.putImageData(patch, x, y)
    } else {
      scratch ??= document.createElement('canvas')
      scratch.width = Math.ceil(w / step)
      scratch.height = Math.ceil(h / step)
      const small = scratch.getContext('2d')!
      small.imageSmoothingEnabled = false
      small.drawImage(ctx.canvas, x, y, w, h, 0, 0, scratch.width, scratch.height)
      const patch = small.getImageData(0, 0, scratch.width, scratch.height)
      filter(patch, Math.max(2, Math.round(mark.weight / step)))
      small.putImageData(patch, 0, 0)
      ctx.save()
      ctx.imageSmoothingEnabled = mark.tool === 'blur'
      ctx.drawImage(scratch, x, y, w, h)
      ctx.restore()
    }
  }
  if (areas.some(({ mark }) => mark.tool !== 'cover')) covers()
  return () => {
    for (const { x, y, w, h } of areas) ctx.putImageData(source, 0, 0, x, y, w, h)
  }
}
