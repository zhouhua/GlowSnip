import { expect, it } from 'vitest'
import { blocks } from '../src/aiMarkdown'

it('keeps fenced code and display math out of ordinary paragraphs', () => {
  expect(blocks('# Title\n\nSee this.\n\n```\nfn main() {}\n```\n\n$$\na+b\n$$\n\n- item')).toEqual([
    { kind: 'h', text: 'Title' },
    { kind: 'p', text: 'See this.' },
    { kind: 'code', text: 'fn main() {}' },
    { kind: 'math', text: 'a+b' },
    { kind: 'li', text: 'item' },
  ])
})
