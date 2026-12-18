let step = 0
;(async () => {
  const q = (s) => document.querySelector(s)
  const wait = async (predicate) => {
    step++
    for (let i = 0; i < 100; i++) {
      if (predicate()) return
      await new Promise((r) => setTimeout(r, 25))
    }
    throw Error()
  }
  const cards = () => [...document.querySelectorAll('.cards article')]
  await wait(() => cards().length === 6)
  const masked = cards()[3]
  masked.querySelector('.star-entry').click()
  await wait(() => masked.querySelector('[aria-pressed=true]'))
  masked.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
  await wait(() => q('.editor .marks'))
  if (
    q('[data-kind=cover]') ||
    Array.from(q('.pixels').getContext('2d').getImageData(270, 130, 1, 1).data).join(',') !==
      '26,29,44,255'
  )
    throw Error()
  q('[data-tool=box]').click()
  await wait(() => q('.properties'))
  const stage = q('.stage'),
    r = q('.pixels').getBoundingClientRect()
  stage.setPointerCapture = () => {}
  for (const type of ['pointerdown', 'pointerup']) {
    const down = type === 'pointerdown'
    stage.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        pointerId: 1,
        buttons: down ? 1 : 0,
        clientX: r.left + (down ? 10 : 150),
        clientY: r.top + (down ? 12 : 100),
      }),
    )
  }
  await wait(() => q('[data-kind=box]') && q('.complete'))
  q('.complete').click()
  await wait(() => cards().length === 7)
  q('nav button:last-child').click()
  await wait(() => q('.clear-history'))
  q('.clear-history').click()
  await wait(() => q('.library-dialog[open]'))
  q('.library-dialog .danger').click()
  await wait(() => !q('.library-dialog') && q('.clear-history').disabled)
  q('nav button:nth-child(2)').click()
  await wait(() => cards().length === 1 && q('.star-entry[aria-pressed=true]'))
  document.title = 'history-ok'
})().catch(() => {
  document.title = 'history-error-' + step
})
