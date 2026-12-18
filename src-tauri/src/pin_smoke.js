let check = 0
;(async () => {
  const q = (s) => document.querySelector(s)
  const wait = async (predicate) => {
    check++
    for (let i = 0; i < 100; i++) {
      if (predicate()) return
      await new Promise((r) => setTimeout(r, 30))
    }
    throw Error()
  }
  const action = (k) => q('[data-action=' + k + ']').click()
  const pixel = (selector, x, y) =>
    Array.from(q(selector).getContext('2d').getImageData(x, y, 1, 1).data).join(',')
  const covered = () => pixel('.pin-image', 40, 40) === '26,29,44,255'
  await wait(() => q('.pin-image') && covered())
  const before = pixel('.pin-image', 130, 90)
  action('top')
  await wait(() => q('[data-action=top][aria-pressed=false]'))
  window.dispatchEvent(new WheelEvent('wheel', { deltaY: -45, clientX: 50, clientY: 30 }))
  await wait(() => q('[role=status]')?.textContent.includes('110%'))
  window.dispatchEvent(new WheelEvent('wheel', { deltaY: 45, metaKey: true }))
  await wait(() => q('[role=status]')?.textContent.includes('95%'))
  for (const accept of [false, true]) {
    action('edit')
    await wait(() => q('[data-kind=box]') && !q('.glow'))
    if (q('[data-kind=cover]') || pixel('.pixels', 40, 40) !== '26,29,44,255') throw Error()
    const r = q('.pixels').getBoundingClientRect()
    for (const type of ['pointerdown', 'pointerup']) {
      q('[data-kind=box] rect').dispatchEvent(
        new PointerEvent(type, {
          bubbles: true,
          clientX: r.left + 130,
          clientY: r.top + 90,
          pointerId: 1,
          buttons: type === 'pointerdown' ? 1 : 0,
        }),
      )
    }
    await wait(() => q('.remove-mark'))
    q('.remove-mark').click()
    await wait(() => !q('[data-kind=box]'))
    if (accept) q('.complete').click()
    else window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await wait(() => q('.pin-image') && covered())
    if ((pixel('.pin-image', 130, 90) !== before) !== accept) throw Error()
  }
  const enabled = (name) => q('[data-action=' + name + ']').getAttribute('aria-pressed') === 'true'
  action('lock')
  await wait(
    () => enabled('lock') && q('[data-action=edit]').disabled && q('[data-action=fold]').disabled,
  )
  action('lock')
  await wait(() => !enabled('lock'))
  action('fold')
  await wait(() => enabled('fold') && q('[data-action=edit]').disabled)
  action('fold')
  await wait(() => !enabled('fold'))
  action('through')
  await wait(() => enabled('through'))
  action('through')
  await wait(() => !enabled('through'))
  action('fold')
  await wait(() => enabled('fold'))
  action('lock')
  await wait(() => enabled('lock'))
  action('close')
})().catch(() => {
  document.title = 'pin-failed-' + check
})
