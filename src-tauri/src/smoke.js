// Synthetic input in the hidden fixture build. There is no real pointer to capture.
;(async () => {
  const waitFor = async (predicate) => {
    for (let i = 0; i < 80; i++) {
      if (predicate()) return
      await new Promise((resolve) => setTimeout(resolve, 40))
    }
    throw Error('Smoke fixture did not settle')
  }
  await waitFor(() => {
    const frame = document.querySelector('.pixels')?.getBoundingClientRect()
    return frame?.width === 800 && frame.height === 600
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
  function pointer(type, [x, y]) {
    stage.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        pointerId: 1,
        buttons: type === 'pointerup' ? 0 : 1,
        clientX: frame.left + (x * frame.width) / 1600,
        clientY: frame.top + (y * frame.height) / 1200,
      }),
    )
  }
  await new Promise((resolve) => setTimeout(resolve, 70))
  pointer('pointerdown', points[0])
  setTimeout(() => {
    pointer('pointerup', points[1])
    const timer = setInterval(async () => {
      const done = document.querySelector('.complete')
      if (done && document.querySelector(reverse ? '.spot.plain' : '.spot.glow')) {
        clearInterval(timer)
        if (location.search.endsWith('=3')) {
          const wait = () => new Promise((resolve) => setTimeout(resolve, 55))
          const tool = (kind) => document.querySelector('[data-tool="' + kind + '"]').click()
          tool('box')
          await wait()
          pointer('pointerdown', [245, 195])
          pointer('pointermove', [770, 342])
          pointer('pointermove', [355, 272])
          pointer('pointerup', [355, 272])
          await waitFor(
            () => document.querySelector('.toolbar') && document.querySelector('.marks g rect'),
          )
          const shapes = () => document.querySelectorAll('.marks g rect')
          if (shapes().length !== 1 || shapes()[0].getAttribute('x') !== '245')
            throw Error('Duplicate or shifted box')
          tool('pen')
          await wait()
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
            () => document.querySelector('.toolbar') && document.querySelector('.marks path'),
          )
          const line = document.querySelector('.marks path')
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
          pointer('pointerdown', [280, 222])
          window.dispatchEvent(new Event('blur'))
          await wait()
          if (
            document.querySelectorAll('.marks path').length !== 1 ||
            !document.querySelector('.toolbar')
          )
            throw Error('Lost focus')
          document.querySelector('.complete').previousElementSibling.previousElementSibling.click()
          setTimeout(
            () => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })),
            140,
          )
        } else done.click()
      }
    }, 60)
  }, 40)
})()
