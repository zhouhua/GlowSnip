import { cloneElement } from 'react'
import type { Mark } from './native'
import { region } from './geometry'
import { hex } from './text'
import { isNumber, isSegment } from './drawing'
import { isMask } from './redaction'
import { anchors, bounds } from './markEditing'

function shape(m: Mark, number: number) {
  const [x, y] = m.points[0],
    [a, b] = m.points[m.points.length - 1]
  const r = region([x, y], [a, b]),
    color = hex(m.color)
  const style = {
    fill: 'none',
    stroke: color,
    strokeWidth: m.weight,
    strokeLinecap: 'round' as const,
  }
  const dim = { x: r.x, y: r.y, width: r.w, height: r.h }
  switch (m.tool) {
    case 'text':
      return (
        <image
          {...dim}
          href={'data:image/png;base64,' + m.text!.raster}
          preserveAspectRatio="none"
        />
      )
    case 'line':
      return <line {...style} x1={x} y1={y} x2={a} y2={b} />
    case 'highlight':
      return <rect {...dim} fill={color} fillOpacity={m.weight / 100} />
    case 'loupe':
      return (
        <g>
          {r.w > 0 && r.h > 0 && (
            <image
              data-loupe=""
              data-x={r.x}
              data-y={r.y}
              data-w={r.w}
              data-h={r.h}
              data-mag={m.weight}
              data-color={m.color}
              x={r.x}
              y={r.y}
              width={r.w}
              height={r.h}
              preserveAspectRatio="none"
              pointerEvents="none"
            />
          )}
          <rect {...dim} fill="transparent" />
        </g>
      )
    case 'number':
    case 'squareNumber': {
      const cx = r.x + r.w / 2,
        cy = r.y + r.h / 2
      const light =
        299 * (m.color >> 16) + 587 * ((m.color >> 8) & 255) + 114 * (m.color & 255) > 155000
      return (
        <g fill={color}>
          {m.tool === 'number' ? (
            <circle cx={cx} cy={cy} r={r.w / 2} />
          ) : (
            <rect {...dim} rx={r.w * 0.2} />
          )}
          <text
            x={cx}
            y={cy}
            dy="0.355em"
            fontFamily="Arial, sans-serif"
            fontWeight={700}
            textAnchor="middle"
            fontSize={r.w * (number < 10 ? 0.62 : number < 100 ? 0.54 : 0.39)}
            fill={light ? '#1a1d2c' : 'white'}
          >
            {number}
          </text>
        </g>
      )
    }
    case 'box':
      return <rect {...style} {...dim} fill={m.fill == null ? 'none' : hex(m.fill)} />
    case 'cover':
    case 'mosaic':
    case 'blur':
      return <rect fill="transparent" {...dim} />
    case 'ellipse':
      return (
        <ellipse
          {...style}
          cx={r.x + r.w / 2}
          cy={r.y + r.h / 2}
          rx={r.w / 2}
          ry={r.h / 2}
          fill={m.fill == null ? 'none' : hex(m.fill)}
        />
      )
    case 'highlighter':
    case 'pen': {
      const gaps = new Set(m.breaks)
      const d = m.points.map(([x, y], i) => (!i || gaps.has(i) ? 'M' : 'L') + x + ' ' + y).join(' ')
      return (
        <path
          {...style}
          strokeLinejoin="round"
          opacity={m.tool === 'highlighter' ? 0.4 : 1}
          d={d}
        />
      )
    }
    case 'arrow': {
      const theta = Math.atan2(b - y, a - x),
        length = Math.min(m.weight * 4.5, Math.hypot(b - y, a - x) * 0.65)
      const tip = (d: number) =>
        'M' +
        a +
        ' ' +
        b +
        'L' +
        (a - length * Math.cos(theta + d)) +
        ' ' +
        (b - length * Math.sin(theta + d))
      return <path {...style} d={'M' + x + ' ' + y + 'L' + a + ' ' + b + tip(-0.48) + tip(0.48)} />
    }
  }
}

export function MarkControls({ mark, scale, index }: { mark: Mark; scale: number; index: number }) {
  const box = bounds(mark)
  return (
    <g className="object-controls" data-mark={index}>
      {!isSegment(mark.tool) && (
        <rect
          x={box.x}
          y={box.y}
          width={box.w}
          height={box.h}
          fill="none"
          stroke="white"
          strokeWidth={scale}
          strokeDasharray={4 * scale + ' ' + 3 * scale}
        />
      )}
      {anchors(mark, box).map(([key, [x, y]]) => (
        <circle
          key={key}
          data-anchor={key}
          cx={x}
          cy={y}
          r={4 * scale}
          strokeWidth={1.5 * scale}
          style={{ cursor: isSegment(mark.tool) ? 'crosshair' : key + '-resize' }}
        />
      ))}
    </g>
  )
}

type Props = { mark: Mark; index?: number; number: number; scale: number }
export function MarkPreview({ mark, index, number, scale }: Props) {
  const visible = shape(mark, number)
  if (index === undefined) return visible
  const stroke =
    !isNumber(mark.tool) &&
    mark.tool !== 'text' &&
    mark.tool !== 'highlight' &&
    mark.tool !== 'loupe' &&
    !isMask(mark.tool)
  return (
    <g data-mark={index} className="object" data-kind={mark.tool}>
      {visible}
      {stroke &&
        cloneElement(visible, { className: 'hit-area', strokeWidth: mark.weight + 8 * scale })}
    </g>
  )
}
