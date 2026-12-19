import type { OcrLine } from './native'

function csvCell(value: string) {
  return /[",\n]/.test(value) ? `"${value.replace(/"/g, '""')}"` : value
}

export function toCsv(rows: string[][]) {
  return rows.map((row) => row.map(csvCell).join(',')).join('\n')
}

export function tableGrid(lines: OcrLine[]): string[][] | null {
  if (lines.length < 4) return null
  const ordered = [...lines].sort((a, b) => a.y - b.y || a.x - b.x)
  const heights = ordered.map((line) => line.h).sort((a, b) => a - b)
  const median = heights[Math.floor((heights.length - 1) / 2)] || 1
  const rows: OcrLine[][] = []
  for (const line of ordered) {
    const row = rows[rows.length - 1]
    if (row && Math.abs(line.y - row[0].y) <= median * 0.6) row.push(line)
    else rows.push([line])
  }
  if (rows.length < 2) return null
  const centers = ordered.map((line) => line.x + line.w / 2).sort((a, b) => a - b)
  const columns: number[] = []
  for (const center of centers) {
    const last = columns[columns.length - 1]
    if (last === undefined || center - last > median * 1.8) columns.push(center)
    else columns[columns.length - 1] = (last + center) / 2
  }
  if (columns.length < 2) return null
  const filled = rows.filter((row) => row.length >= 2).length
  if (filled < 2) return null
  return rows.map((row) => {
    const cells = Array.from({ length: columns.length }, () => '')
    for (const line of row) {
      const center = line.x + line.w / 2
      let best = 0
      for (let i = 1; i < columns.length; i++) {
        if (Math.abs(center - columns[i]) < Math.abs(center - columns[best])) best = i
      }
      cells[best] = cells[best] ? cells[best] + ' ' + line.text.trim() : line.text.trim()
    }
    return cells
  })
}
