// Optional browser integration check. Run after npm run build with Playwright and Chrome.
const assert = require('node:assert/strict')
const path = require('node:path')
const { chromium } = require('playwright')

;(async () => {
  const browser = await chromium.launch({ channel: 'chrome', headless: true })
  try {
    const page = await browser.newPage({ viewport: { width: 1096, height: 736 }, deviceScaleFactor: 2 })
    page.setDefaultTimeout(5000)
    await page.route('**/*', (route) => {
      const file = new URL(route.request().url()).pathname
      if (!/^\/(assets\/[\w.-]+|mark.svg|ridges.png)?$/.test(file)) return route.abort()
      return route.fulfill({ path: path.join('dist', file === '/' ? 'index.html' : file) })
    })
    await page.addInitScript(() => {
      window.calls = []
      window.isTauri = true
      window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
      window.__TAURI_INTERNALS__ = {
        transformCallback: () => 1,
        invoke: async (cmd, args) => {
          if (['pick', 'cancel', 'begin'].includes(cmd))
            window.calls.push({ cmd, ...args, modal: !!document.querySelector('dialog[open]') })
          if (cmd === 'metadata')
            return { id: 1, width: 2192, height: 1472, windows: [], contents: [], source: 'screen', multi: true }
          if (cmd === 'pixels') return new Uint8Array(2192 * 1472 * 4).fill(255).buffer
          if (cmd === 'permission_status') return 'granted'
          if (cmd === 'history') return { policy: { enabled: true, days: 7, mb: 500 }, items: [] }
          if (cmd === 'pin_list') return []
          return 1
        },
      }
    })
    await page.goto('http://fixture.local/')
    const delay = async () => {
      await page.click('aside .quick-tools button:nth-child(2)')
      await page.click('dialog[open] .quick-tools button')
      await page.waitForSelector('dialog[open] strong')
    }
    await delay()
    await page.keyboard.press('Escape')
    await page.waitForTimeout(3300)
    assert.deepEqual(await page.evaluate(() => window.calls), [])
    await delay()
    await page.waitForTimeout(3300)
    assert.deepEqual(await page.evaluate(() => window.calls), [
      { cmd: 'begin', glow: true, picker: false, modal: false },
    ])
    await page.goto('http://fixture.local/?capture=1&picker=true')
    await page.waitForSelector('.capture-hint')
    await page.mouse.move(100, 100)
    await page.waitForSelector('.lens')
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press('Tab')
    await page.keyboard.press('c')
    await page.waitForFunction(() => window.calls.length === 1)
    await page.mouse.click(150, 150)
    await page.waitForFunction(() => window.calls.length === 3)
    assert.deepEqual(await page.evaluate(() => window.calls), [
      { cmd: 'pick', id: 1, x: 201, y: 200, mode: 1, modal: false },
      { cmd: 'pick', id: 1, x: 300, y: 300, mode: 1, modal: false },
      { cmd: 'cancel', id: 1, modal: false },
    ])
  } finally {
    await browser.close()
  }
})()
