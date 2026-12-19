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
  const sessionId = new URLSearchParams(location.search).get('capture')
  const reverse = sessionId === '2'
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
  if (sessionId === '9') {
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    return
  }
  if (sessionId === '8') {
    // These are logical positions in the 800x600 viewport, irrespective of the
    // backing resolution. Release past the right edge without waiting for IPC.
    if (document.querySelector('.pixels').width !== 800) throw Error('Wrong secondary frame')
    pointer('pointerdown', [200, 160])
    pointer('pointermove', [1800, 360])
    pointer('pointerup', [1800, 360])
    await waitFor(() => document.querySelector('.complete'))
    if (!document.querySelector('.tag').textContent.includes('700 × 100')) throw Error('Wrong crop')
    document.querySelector('.complete').click()
    return
  }
  if (sessionId === '1') {
    pointer('pointermove', [200, 160])
    await waitFor(() => document.querySelector('.lens')?.textContent.includes('#D5E4FF'))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab' }))
    await waitFor(() => document.querySelector('.lens')?.textContent.includes('rgb(213, 228, 255)'))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'c' }))
    await waitFor(() => document.querySelector('.capture-hint')?.textContent.includes('200, 160'))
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
  if (sessionId === '1' || reverse) {
    document.querySelector('.complete').click()
    return
  }
  const checkToolbar = () => {
    const toolbar = document.querySelector('.toolbar')
    const panel = toolbar.querySelector('.properties')
    if (
      Array.from(toolbar.querySelectorAll('button')).some((b) => b.textContent.trim() || !b.title)
    )
      throw Error('Expected icons with tooltips')
    if (
      getComputedStyle(toolbar).columnGap !== '6px' ||
      getComputedStyle(panel).columnGap !== '5px'
    )
      throw Error('Toolbar gap')
    const active = toolbar
      .querySelector(':scope > button[aria-pressed=true]')
      .getBoundingClientRect()
    const bounds = panel.getBoundingClientRect()
    const mid = (active.left + active.right) / 2
    if (mid < bounds.left || mid > bounds.right || bounds.left < 0 || bounds.right > innerWidth)
      throw Error('Misaligned controls')
  }
  const wait = () => new Promise((resolve) => setTimeout(resolve, 55))
  const tool = (kind) => document.querySelector('[data-tool="' + kind + '"]').click()
  if (sessionId === '3') {
    const ctx = document.querySelector('.pixels').getContext('2d')
    const pixel = (x, y) => Array.from(ctx.getImageData(x, y, 1, 1).data).join(',')
    const draw = async (start, end, count) => {
      pointer('pointerdown', start)
      pointer('pointermove', end)
      pointer('pointerup', end)
      await waitFor(
        () =>
          document.querySelector('.toolbar') &&
          document.querySelectorAll('.object').length === count,
      )
    }
    const pick = async (selector) => {
      document.querySelector(selector).click()
      await waitFor(() => document.querySelector(selector + '[aria-pressed=true]'))
    }
    tool('mosaic')
    await waitFor(() => document.querySelector('[data-mask=mosaic]'))
    checkToolbar()
    await draw([336, 248], [240, 200], 1)
    if (pixel(240, 200) !== '47,101,132,255' || pixel(263, 223) !== '47,101,132,255')
      throw Error('Mosaic preview')
    await pick('[data-mask=blur]')
    await pick('[data-level="0"]')
    await draw([390, 210], [450, 278], 2)
    if (pixel(390, 210) !== '177,26,129,255') throw Error('Blur preview')
    await draw([470, 290], [530, 330], 3)
    pointer('pointerdown', [495, 305])
    pointer('pointerup', [495, 305])
    await waitFor(() => document.querySelector('.remove-mark'))
    await pick('[data-mask=cover]')
    if (pixel(470, 290) !== '26,29,44,255') throw Error('Cover preview')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', metaKey: true }))
    await waitFor(() => document.querySelectorAll('.object[data-kind=blur]').length === 2)
    if (pixel(470, 290) === '26,29,44,255') throw Error('Undo cover')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', metaKey: true, shiftKey: true }))
    await waitFor(() => document.querySelector('.object[data-kind=cover]'))
    document.querySelector('.complete').click()
    return
  }
  if (sessionId === '4') {
    const text = () => document.querySelector('textarea.text-input')
    const type = async (value) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(
        text(),
        value,
      )
      text().dispatchEvent(new Event('input', { bubbles: true }))
      await wait()
    }
    const key = (key, options = {}) =>
      text().dispatchEvent(
        new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...options }),
      )
    const click = async (selector) => {
      document.querySelector(selector).click()
      await waitFor(() => document.querySelector(selector + '[aria-pressed=true]'))
    }
    tool('text')
    await waitFor(() => document.querySelector('.text-size'))
    pointer('pointerdown', [232, 185])
    pointer('pointerup', [232, 185])
    await waitFor(text)
    await type('流光')
    text().dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))
    if (!key('Enter', { metaKey: true, isComposing: true })) throw Error('IME handled by editor')
    text().dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }))
    if (!key('Enter') || !key('c', { metaKey: true }) || !key('z', { metaKey: true }))
      throw Error('Editing captured a shortcut')
    await click('[data-bold]')
    await click('[data-color=background]')
    await click('.text-properties [title="#1a1d2c"]')
    await click('[data-color=ink]')
    await click('.text-properties [title="#ffffff"]')
    key('Enter', { metaKey: true })
    await waitFor(() => document.querySelector('.object image') && !text())
    const x = frame.left + 135,
      y = frame.top + 105
    document
      .elementFromPoint(x, y)
      .dispatchEvent(new MouseEvent('dblclick', { clientX: x, clientY: y, bubbles: true }))
    await waitFor(text)
    if (text().value !== '流光') throw Error('Lost editable text')
    await type('流光截图\nMix 70%')
    document.querySelector('.complete').click()
    return
  }
  if (sessionId === '5') {
    const choose = async (selector) => {
      document.querySelector(selector).click()
      await waitFor(() => document.querySelector(selector + '[aria-pressed=true]'))
    }
    const draw = async (kind, start, end = start) => {
      pointer('pointerdown', start)
      pointer('pointermove', end)
      pointer('pointerup', end)
      await waitFor(
        () =>
          document.querySelector('.toolbar') &&
          document.querySelector('.object[data-kind=' + kind + ']'),
      )
    }
    await choose('[data-tool=arrow]')
    await choose('[data-variant=line]')
    await draw('line', [220, 180], [370, 180])
    await choose('[data-tool=highlight]')
    await choose('[data-weight="20"]')
    checkToolbar()
    await draw('highlight', [383, 253], [218, 209])
    await choose('[data-tool=pen]')
    await choose('[data-variant=highlighter]')
    await draw('highlighter', [230, 300], [355, 300])
    await choose('[data-tool=number]')
    checkToolbar()
    await draw('number', [460, 207])
    await choose('[data-variant=squareNumber]')
    await draw('squareNumber', [540, 300])
    const labels = () =>
      Array.from(document.querySelectorAll('.object text'), (el) => el.textContent).join(',')
    if (labels() !== '1,2') throw Error('Bad numbering')
    pointer('pointerdown', [460, 207])
    pointer('pointerup', [460, 207])
    await waitFor(() => document.querySelector('.remove-mark'))
    document.querySelector('.remove-mark').click()
    await waitFor(() => labels() === '1' && !!document.querySelector('[data-kind=squareNumber]'))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', metaKey: true }))
    await waitFor(() => labels() === '1,2')
    document.querySelector('.complete').click()
    return
  }
  if (sessionId === '6') {
    tool('mosaic')
    await waitFor(() => document.querySelector('[data-mask=cover]'))
    document.querySelector('[data-mask=cover]').click()
    await waitFor(() => document.querySelector('[data-mask=cover][aria-pressed=true]'))
    pointer('pointerdown', [230, 190])
    pointer('pointerup', [270, 230])
    await waitFor(() => document.querySelector('[data-kind=cover]'))
    tool('box')
    await waitFor(() => document.querySelector('[data-tool=box][aria-pressed=true]'))
    pointer('pointerdown', [330, 220])
    pointer('pointerup', [480, 320])
    await waitFor(() => document.querySelector('[data-kind=box]'))
    document.querySelector('.pin-capture').click()
    return
  }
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
  await waitFor(() => document.querySelector('[data-confirm-save]'))
  document.querySelector('[data-confirm-save]').click()
  await wait()
  key('Escape')
})().catch(() => {
  document.title = 'fixture-failed-' + checkpoint
})
