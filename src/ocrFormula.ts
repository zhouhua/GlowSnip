const greek: Record<string, string> = {
  α: '\\alpha',
  β: '\\beta',
  γ: '\\gamma',
  δ: '\\delta',
  θ: '\\theta',
  λ: '\\lambda',
  μ: '\\mu',
  π: '\\pi',
  σ: '\\sigma',
  φ: '\\phi',
  ω: '\\omega',
  Δ: '\\Delta',
  Σ: '\\Sigma',
  Ω: '\\Omega',
}

const symbols: [RegExp, string][] = [
  [/×/g, '\\times '],
  [/÷/g, '\\div '],
  [/±/g, '\\pm '],
  [/≤/g, '\\leq '],
  [/≥/g, '\\geq '],
  [/≠/g, '\\neq '],
  [/∞/g, '\\infty '],
  [/∑/g, '\\sum '],
  [/∫/g, '\\int '],
  [/√\s*\(([^)]+)\)/g, '\\sqrt{$1}'],
  [/√\s*([A-Za-z0-9]+)/g, '\\sqrt{$1}'],
]

export function looksLikeFormula(text: string) {
  const value = text.trim()
  if (value.length < 3 || value.length > 240) return false
  if (/https?:\/\//i.test(value) || /@/.test(value)) return false
  return /[=+\-×÷±≤≥≠∞∑∫√^_]|\\frac|\d\s*[α-ωΑ-Ω]|[α-ωΑ-Ω]\s*\d/.test(value)
}

export function toLatex(text: string) {
  let value = text.trim()
  for (const [pattern, replacement] of symbols) value = value.replace(pattern, replacement)
  value = value.replace(/[α-ωΑ-Ω]/g, (ch) => greek[ch] ?? ch)
  value = value.replace(/([A-Za-z0-9)])\s*\/\s*([A-Za-z0-9(]+)/g, '\\frac{$1}{$2}')
  value = value.replace(/\s+/g, ' ').trim()
  return value.startsWith('$') ? value : `$${value}$`
}

export function formulas(text: string) {
  return text
    .split('\n')
    .map((line) => line.trim())
    .filter(looksLikeFormula)
    .map(toLatex)
}
