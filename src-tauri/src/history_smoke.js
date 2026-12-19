let step = 0
;(async () => {
  const q = (s) => document.querySelector(s)
  // Hidden WebKit windows throttle polling. Observe the actual UI transition.
  const wait = (predicate) => new Promise((resolve, reject) => {
    step++
    const observer = new MutationObserver(check)
    const timer = setTimeout(() => {
      observer.disconnect()
      reject(Error())
    }, 2500)
    function check() {
      if (!predicate()) return
      observer.disconnect()
      clearTimeout(timer)
      resolve()
    }
    observer.observe(document.body, {
      childList: true, attributes: true, subtree: true, characterData: true,
    })
    check()
  })
  const cards = () => [...document.querySelectorAll('.cards article')]
  await wait(() => cards().length === 6)
  q('aside .quick-tools button:last-child').click()
  await wait(() => q('.color-row')?.textContent.includes('#D5E4FF'))
  q('.color-row button:nth-child(2)').click()
  await wait(() => q('.color-row')?.children.length === 2)
  q('.capture-options').close()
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
  q('nav button:first-child').click()
  const fixture = document.createElement('canvas')
  fixture.width = 180
  fixture.height = 96
  const ctx = fixture.getContext('2d')
  ctx.fillStyle = '#22aa66'
  ctx.fillRect(0, 0, 180, 96)
  const blob = await new Promise((resolve) => fixture.toBlob(resolve))
  const transfer = new DataTransfer()
  transfer.items.add(new File([blob], 'test.png', { type: 'image/png' }))
  // Exercise both event routes using only in-memory data. Cancelling either
  // imported draft must leave the catalog and original favorite unchanged.
  for (const [eventName, property] of [
    ['drop', 'dataTransfer'],
    ['paste', 'clipboardData'],
  ]) {
    // Allow React to reinstall the drop and paste listeners after leaving the editor.
    await new Promise((resolve) => setTimeout(resolve, 25))
    const e = new Event(eventName, { bubbles: true, cancelable: true })
    Object.defineProperty(e, property, { value: transfer })
    window.dispatchEvent(e)
    await wait(() => q('.editor .marks'))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await wait(() => q('.library') && cards().length === 1)
  }
  const input = q('input[type=file]')
  input.files = transfer.files
  input.dispatchEvent(new Event('change', { bubbles: true }))
  await wait(() => q('.editor .marks'))
  if (
    q('.pixels').width !== 180 ||
    Array.from(q('.pixels').getContext('2d').getImageData(12, 12, 1, 1).data).join(',') !==
      '34,170,102,255'
  )
    throw Error()
  q('.complete').click()
  await wait(() => cards().length === 2)
  q('.multi-select').click()
  await wait(() => q('.batch-bar'))
  q('.batch-bar button').click()
  await wait(() => document.querySelectorAll('.chosen').length === 2)
  q('.batch-bar button:nth-of-type(3)').click()
  await wait(() => q('.library-dialog input'))
  const tag = q('.library-dialog input')
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(tag, 'QA')
  tag.dispatchEvent(new Event('input', { bubbles: true }))
  await wait(() => q('.library-dialog .primary:enabled'))
  q('.library-dialog .primary').click()
  await wait(() => q('.tag-filter') && !q('.batch-bar'))
  q('.multi-select').click()
  await wait(() => q('.batch-bar'))
  q('.batch-bar button').click()
  const trash = () =>
    [...document.querySelectorAll('.batch-bar button')].find((b) =>
      /删除所选普通记录|Delete non-favorites/.test(b.title),
    )
  await wait(() => trash() && !trash().disabled)
  trash().click()
  await wait(() => q('.library-dialog .danger'))
  q('.library-dialog .danger').click()
  await wait(() => cards().length === 1 && q('.star-entry[aria-pressed=true]'))
  document.title = 'history-ok'
})().catch(() => {
  document.title = 'history-error-' + step
})
