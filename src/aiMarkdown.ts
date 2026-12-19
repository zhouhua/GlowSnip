export type Block =
  | { kind: 'p'; text: string }
  | { kind: 'h'; text: string }
  | { kind: 'li'; text: string }
  | { kind: 'code'; text: string }
  | { kind: 'math'; text: string }

export function blocks(source: string): Block[] {
  const lines = source.replace(/\r\n/g, '\n').split('\n')
  const out: Block[] = []
  let i = 0
  while (i < lines.length) {
    const line = lines[i]
    if (line.startsWith('```')) {
      const body: string[] = []
      i += 1
      while (i < lines.length && !lines[i].startsWith('```')) {
        body.push(lines[i])
        i += 1
      }
      out.push({ kind: 'code', text: body.join('\n') })
      i += 1
      continue
    }
    if (line.trim() === '$$') {
      const body: string[] = []
      i += 1
      while (i < lines.length && lines[i].trim() !== '$$') {
        body.push(lines[i])
        i += 1
      }
      out.push({ kind: 'math', text: body.join('\n') })
      i += 1
      continue
    }
    if (/^#{1,3} /.test(line)) {
      out.push({ kind: 'h', text: line.replace(/^#{1,3} /, '') })
    } else if (/^[-*] /.test(line)) {
      out.push({ kind: 'li', text: line.slice(2) })
    } else if (line.trim()) {
      out.push({ kind: 'p', text: line })
    }
    i += 1
  }
  return out
}
