import { expect, it } from 'vitest'
import { findTokens } from '../src/ocrText'

it('lists links, mail and phone numbers without splitting a url', () => {
  const tokens = findTokens(
    'See https://glow.example/a?id=13800138000. Mail me@glow.dev or +86 138-0013-8000.',
  )
  expect(tokens).toEqual([
    { kind: 'url', value: 'https://glow.example/a?id=13800138000' },
    { kind: 'email', value: 'me@glow.dev' },
    { kind: 'phone', value: '+86 138-0013-8000' },
  ])
})
