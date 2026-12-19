import { expect, it } from 'vitest'
import { formulas, looksLikeFormula, toLatex } from '../src/ocrFormula'

it('turns a recognized equation into latex without sending the image', () => {
  expect(looksLikeFormula('E = mc^2')).toBe(true)
  expect(toLatex('E = mc^2')).toBe('$E = mc^2$')
  expect(toLatex('α + β = π')).toBe('$\\alpha + \\beta = \\pi$')
  expect(toLatex('√(x+1)')).toBe('$\\sqrt{x+1}$')
  expect(toLatex('a/b')).toBe('$\\frac{a}{b}$')
})

it('ignores links and ordinary sentences', () => {
  expect(looksLikeFormula('https://glow.example/a=1')).toBe(false)
  expect(looksLikeFormula('Please open the settings panel.')).toBe(false)
  expect(formulas('Hello\nE = mc^2\nmail me@glow.dev')).toEqual(['$E = mc^2$'])
})
