// Synthetic input in the hidden fixture build. There is no real pointer to capture.
let checkpoint = 0
;(async () => {
  // WebKit throttles timers in hidden windows. Await a DOM change after IPC.
  const waitFor = (predicate) =>
    new Promise((resolve, reject) => {
      checkpoint++
      const observer = new MutationObserver(check)
      const timeout = setTimeout(() => {
        observer.disconnect()
        reject(Error('Smoke fixture did not settle'))
      }, 3200)
      function check() {
        if (predicate()) {
          observer.disconnect()
          clearTimeout(timeout)
          resolve()
        }
      }
      observer.observe(document.body, { childList: true, subtree: true, attributes: true })
      check()
    })
  await waitFor(() => {
    const frame = document.querySelector('.pixels')?.getBoundingClientRect()
    return frame?.width === 800 && frame.height === 600 && document.querySelector('.marks')
  })
  const stage = document.querySelector('.stage')
  const frame = document.querySelector('.pixels').getBoundingClientRect()
  if (frame.width !== 800 || frame.height !== 600) throw Error('Expected a 2x calibration image')
  const reverse = location.search.endsWith('=2')
  const points = [
    [200, 160],
    [600, 360],
  ]
  if (reverse) points.reverse()
  stage.setPointerCapture = () => {}
  function pointer(type, [x, y], altKey = false) {
    const target =
      type === 'pointerdown' && document.querySelector('.toolbar')
        ? document.elementFromPoint(frame.left + x / 2, frame.top + y / 2)
        : stage
    target.dispatchEvent(
      new PointerEvent(type, {
        altKey,
        bubbles: true,
        pointerId: 1,
        buttons: type === 'pointerup' ? 0 : 1,
        clientX: frame.left + (x * frame.width) / 1600,
        clientY: frame.top + (y * frame.height) / 1200,
      }),
    )
  }
  // Do not leave a synthetic button down across a window reposition or blur.
  pointer('pointerdown', points[0])
  pointer('pointermove', points[1])
  pointer('pointerup', points[1])
  await waitFor(
    () =>
      document.querySelector('.complete') &&
      document.querySelector(reverse ? '.spot.plain' : '.spot.glow'),
  )
  if (!location.search.endsWith('=3')) {
    document.querySelector('.complete').click()
    return
  }
  const wait = () => new Promise((resolve) => setTimeout(resolve, 55))
  const tool = (kind) => document.querySelector('[data-tool="' + kind + '"]').click()
  tool('box')
  await waitFor(() => document.querySelector('[data-tool=box][aria-pressed=true]'))
  pointer('pointerdown', [245, 195])
  pointer('pointermove', [770, 342])
  pointer('pointermove', [355, 272])
  pointer('pointerup', [355, 272])
  await waitFor(
    () =>
      document.querySelector('.toolbar') && document.querySelector('.object > rect:first-child'),
  )
  const shapes = () => document.querySelectorAll('.object > rect:first-child')
  if (shapes().length !== 1 || shapes()[0].getAttribute('x') !== '245')
    throw Error('Duplicate or shifted box')
  tool('pen')
  await waitFor(() => document.querySelector('[data-tool=pen][aria-pressed=true]'))
  pointer('pointerdown', [280, 222])
  pointer('pointermove', [750, 222])
  pointer('pointermove', [750, 322])
  pointer('pointermove', [350, 322])
  // Simulate an OS release outside the overlay. No pointerup is delivered.
  stage.dispatchEvent(
    new PointerEvent('pointermove', {
      pointerId: 1,
      buttons: 0,
      bubbles: true,
      clientX: 225,
      clientY: 175,
    }),
  )
  await waitFor(
    () =>
      document.querySelector('.toolbar') && document.querySelector('.object > path:first-child'),
  )
  const line = document.querySelector('.object > path:first-child')
  if (
    !line ||
    line.getAttribute('d').split('M').length !== 3 ||
    !document.querySelector('.toolbar')
  )
    throw Error('Stuck stroke')
  const before = line.getAttribute('d')
  stage.dispatchEvent(
    new PointerEvent('pointermove', {
      pointerId: 1,
      buttons: 0,
      bubbles: true,
      clientX: 275,
      clientY: 201,
    }),
  )
  await wait()
  if (line.getAttribute('d') !== before) throw Error('Pen continued without a button')
  pointer('pointerdown', [280, 222], true)
  window.dispatchEvent(new Event('blur'))
  await wait()
  if (
    document.querySelectorAll('.object > path:first-child').length !== 1 ||
    !document.querySelector('.toolbar')
  )
    throw Error('Lost focus')
  const key = (key, modifiers = {}) =>
    window.dispatchEvent(new KeyboardEvent('keydown', { key, ...modifiers }))
  const right = () => stage.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }))
  const box = () => shapes()[0]
  const drag = async (start, end, alt = false) => {
    pointer('pointerdown', start, alt)
    pointer('pointermove', end)
    await waitFor(() => !document.querySelector('.toolbar'))
    pointer('pointerup', end)
    await waitFor(() => document.querySelector('.toolbar'))
  }
  // Hit the outline while Pen is active. This must update the box in place.
  await drag([245, 245], [265, 255])
  await waitFor(() => document.querySelector('.remove-mark') && box()?.getAttribute('x') === '265')
  if (shapes().length !== 1 || box().getAttribute('y') !== '205') throw Error('Move object')
  await drag([375, 282], [407, 302])
  await waitFor(() => box()?.getAttribute('width') === '142')
  document.querySelector('.properties button[title="#427bff"]').click()
  await waitFor(() => box()?.getAttribute('stroke') === '#427bff')
  key('ArrowLeft')
  await waitFor(() => box()?.getAttribute('x') === '264')
  right()
  await waitFor(
    () =>
      !document.querySelector('.remove-mark') &&
      document.querySelector('[data-tool=pen][aria-pressed=true]'),
  )
  // Option forces a new stroke on the selected outline, without moving the box.
  await drag([264, 256], [300, 280], true)
  await waitFor(() => document.querySelectorAll('.object').length === 3)
  right()
  await waitFor(() => !document.querySelector('.properties'))
  await drag([264, 256], [264, 256])
  await waitFor(() => document.querySelector('.object-controls[data-mark="2"]'))
  await drag([335, 302], [335, 302])
  await waitFor(() => document.querySelector('.object-controls[data-mark="0"]'))
  key('Backspace')
  await waitFor(() => !box() && document.querySelectorAll('.object').length === 2)
  key('z', { metaKey: true })
  await waitFor(() => box()?.getAttribute('stroke') === '#427bff')
  if (box()?.getAttribute('x') !== '264' || box().getAttribute('height') !== '97')
    throw Error('Undo restored the wrong layer')
  key('z', { metaKey: true, shiftKey: true })
  await waitFor(() => !box())
  document.querySelector('.complete').previousElementSibling.previousElementSibling.click()
  await wait()
  key('Escape')
})().catch(() => {
  document.title = 'fixture-failed-' + checkpoint
})
