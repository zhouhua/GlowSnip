// Synthetic input in the hidden fixture build. There is no real pointer to capture.
setTimeout(() => {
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
        clientX: frame.left + (x * frame.width) / 1600,
        clientY: frame.top + (y * frame.height) / 1200,
      }),
    )
  }
  pointer('pointerdown', points[0])
  setTimeout(() => {
    pointer('pointerup', points[1])
    const timer = setInterval(() => {
      const done = document.querySelector('.complete')
      if (done && document.querySelector(reverse ? '.spot.plain' : '.spot.glow')) {
        clearInterval(timer)
        if (location.search.endsWith('=3')) {
          done.previousElementSibling.previousElementSibling.click()
          setTimeout(
            () => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' })),
            140,
          )
        } else done.click()
      }
    }, 60)
  }, 40)
}, 120)
