// After npm run build at the root and cargo build --locked --offline --example browser
// in this crate, run node tests/browser.mjs with the same CARGO_TARGET_DIR.
import { overview } from './browser/sky.mjs'
import { field } from './browser/field.mjs'
import { irsa } from './browser/irsa.mjs'
import { controlledReplay, navigation } from './browser/replay.mjs'
import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { createConnection } from 'node:net'
import { resolve } from 'node:path'
import { isDeepStrictEqual } from 'node:util'

const port = 4184
const host = '127.0.0.1:' + port
const origin = 'http://' + host
const first = '3367316265315015017'
const adjacent = '3367316265315015018'
const second = '3371321755315015006'
const kinds = ['Template', 'Science', 'Difference']
const packageDir = resolve('../../.local/demo')
const march = (time) => Date.parse('2026-03-' + time + 'Z')
const target = process.env.CARGO_TARGET_DIR || 'target'
const executable = resolve(
  target,
  'debug/examples/browser' + (process.platform === 'win32' ? '.exe' : ''),
)

async function checkHttp() {
  const at = Date.parse('2026-03-22T07:59:59.999Z')
  const stepped = await fetch(origin + '/api/view?at=' + at + '&step=next', { redirect: 'error' })
  assert.equal(stepped.status, 200)
  assert.equal(stepped.headers.get('cache-control'), 'no-store')
  const direct = await fetch(origin + '/api/view?at=' + (at + 1), { redirect: 'error' })
  assert.equal(direct.status, 200)
  const view = await stepped.json()
  assert.equal(view.at, at + 1)
  assert.ok(isDeepStrictEqual(view, await direct.json()), 'Step and direct lookup differ')
  for (const [url, file] of [
    ['/', 'src/web/index.html'],
    ['/main.css', 'dist/main.css'],
    ['/main.js', 'dist/main.js'],
    ['/inter-latin-wght-normal.woff2', 'dist/inter-latin-wght-normal.woff2'],
  ]) {
    const response = await fetch(origin + url, { redirect: 'error' })
    assert.equal(response.status, 200)
    assert.deepEqual(Buffer.from(await response.arrayBuffer()), await readFile('../../' + file))
  }

  // Use raw requests so the client cannot normalize traversal or duplicate headers.
  const local = 'Host: ' + host
  for (const [status, target, headers = local, method = 'GET'] of [
    [200, '/api/view', local + '\r\nOrigin: ' + origin + '\r\nSec-Fetch-Site: same-origin'],
    [403, '/api/view', 'Accept: application/json'],
    [403, '/api/view', 'Host: localhost:' + port],
    [403, '/api/view', 'Host: 127.0.0.1:4183'],
    [403, '/', local + '\r\nHOST: ' + host],
    [403, '/', local + '\r\nOrigin: https://example.org'],
    [403, '/', local + '\r\nOrigin: http://127.0.0.1:4183'],
    [403, '/', local + '\r\nOrigin: ' + origin + '\r\nOrigin: null'],
    [403, '/main.js', local + '\r\nSec-Fetch-Site: same-site'],
    [403, '/', local + '\r\nSec-Fetch-Site: cross-site'],
    [405, '/api/view', local, 'POST'],
    [400, '/api/view', local + '\r\nTransfer-Encoding: chunked'],
    [400, '/api/view', local + '\r\nContent-Length: 1'],
    [400, '/api/view?at=1&at=2'],
    [400, '/api/view?at=1.5'],
    [400, '/api/view?two-epochs=true'],
    [431, '/', local + '\r\nX-Long: ' + 'x'.repeat(8192)],
    [404, '/api/cutouts/anything.png'],
    [404, '/.local/demo/replay.json'],
    [404, '/.local/qualification-0014/ztf_20260322316250_000417_zg_c14_o_q2_alerts_ztf.tar.gz'],
    [404, '/%2e%2e/Cargo.toml'],
    [404, '/fixtures/a/evidence/44084.json'],
    [404, '/fixtures/a/media/22-science.png'],
  ]) {
    const socket = createConnection(port, '127.0.0.1')
    socket.setTimeout(5000, () => socket.destroy(Error('Request timed out')))
    const request = method + ' ' + target + ' HTTP/1.1\r\n' + headers + '\r\n\r\n'
    // Fill the header budget without queuing a surplus that can reset the socket on close.
    socket.write(status === 431 ? request.slice(0, 8192) : request)
    let response = ''
    for await (const chunk of socket) response += chunk
    assert.equal(response.split(' ')[1], String(status), target)
    assert.match(response, /Cache-Control: no-store/i)
    assert.match(response, /Cross-Origin-Resource-Policy: same-origin/i)
    assert.doesNotMatch(response, /access-control-allow-origin/i)
    if (status !== 200) assert.ok(response.endsWith('\r\n\r\n'))
  }
}

async function freshPage(browser, width, height) {
  const mobile = width === 390
  const context = await browser.newContext({
    viewport: { width, height },
    hasTouch: mobile,
    isMobile: mobile,
    serviceWorkers: 'block',
    timezoneId: 'America/New_York',
    locale: 'de-DE',
  })
  const errors = []
  await context.route('**/*', (route) => {
    if (new URL(route.request().url()).origin === origin) return route.continue()
    errors.push('External request')
    return route.abort()
  })
  await context.routeWebSocket('**/*', (socket) => {
    errors.push('WebSocket request')
    return socket.close()
  })
  const page = await context.newPage()
  page.on('pageerror', (error) => errors.push(error.message))
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text())
  })
  page.setDefaultTimeout(5000)
  await page.clock.setFixedTime(new Date('2031-02-03T19:23:00Z'))
  const button = (name) => page.getByRole('button', { name, exact: true })
  const activate = (locator) => (mobile ? locator.tap() : locator.press('Enter'))
  const at = (time) => expect(page.locator('#clock')).toHaveText(time + ' UTC')
  const dialog = page.getByRole('dialog')
  const details = page.locator('aside')
  const article = (number) => dialog.locator('article').filter({ hasText: 'GCN ' + number })
  const open = async () => {
    await activate(button('Evidence'))
    await expect(dialog).toContainText('Synthetic delivery')
    assert.ok(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth))
  }
  const dismiss = async () => {
    await page.keyboard.press('Escape')
    // The dialog's close handler restores focus after the native dismissal.
    await expect(page.locator('#modal')).toBeEmpty()
  }
  const close = async () => {
    await context.close()
    assert.deepEqual(errors, [])
  }
  return { page, mobile, activate, button, at, dialog, details, article, open, dismiss, close }
}

// Exercise the actual image tabs and inspect the external links without opening them.
async function checkSlots({ dialog, activate }, candid, day, { failed = -1, local = false } = {}) {
  for (const [i, kind] of kinds.entries()) {
    const name = i === 0 ? 'Open Reference' : kind
    await activate(dialog.getByRole('button', { name, exact: true }))
    await expect(dialog.locator('code')).toHaveText(candid)
    await expect(dialog.getByRole('link', { name: 'ZTF via Fink' })).toHaveAttribute(
      'href',
      'https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTF26aaonmha&candid=' +
        candid +
        '&kind=' +
        kind,
    )
    const preview = dialog.locator('.enlarged')
    const receipt = dialog.locator('.imageReceipt')
    await expect(dialog).toContainText('Measurement received')
    await expect(dialog).toContainText('External archives may include later edits')
    if (!day || i === failed) {
      await expect(preview).toHaveText('Image unavailable')
      await expect(preview.locator('img')).toHaveCount(0)
      await expect(receipt).toContainText(
        i === failed
          ? 'failed its binding check'
          : /Unverified image|ambiguous|No synthetic image received/,
      )
      await expect(receipt).not.toContainText('Image received')
    } else {
      await expect(receipt).toContainText(local ? 'ZTF via Fink' : 'Synthetic test image')
      const time = local ? '08:00:00' : '08:05:00'
      await expect(receipt).toContainText('Image received ' + day + ' Mar 2026 · ' + time + ' UTC')
      const png = await readFile(
        local
          ? resolve(packageDir, 'cutouts', candid + '_' + kind + '.png')
          : '../../fixtures/a/media/' + day + '-' + kind.toLowerCase() + '.png',
      )
      const img = preview.getByRole('img')
      // Avoid dumping private PNGs in failure logs.
      assert.ok(
        (await img.getAttribute('src')) === 'data:image/png;base64,' + png.toString('base64'),
        'Expected exact ' + kind + ' bytes for ' + candid,
      )
      await expect(img).toBeVisible()
      assert.deepEqual(
        await img.evaluate(async (el) => {
          await el.decode()
          return [el.naturalWidth, el.naturalHeight]
        }),
        local ? [63, 63] : [128, 128],
      )
    }
  }
  await activate(dialog.getByRole('button', { name: 'View light curve and evidence' }))
}

async function replay(browser, width, height) {
  const ui = await freshPage(browser, width, height)
  const { page, mobile, activate, button, at, dialog, details, article, open, dismiss, close } = ui
  const checkTouch = async (name) => {
    const box = await button(name).boundingBox()
    assert.ok(box.width >= 44 && box.height >= 44, name + ' needs a 44 px touch target')
    console.log('390 px viewport', name, box.width, '×', box.height, 'CSS px')
  }
  // A seek before the opening response must not replace the initial snapshot.
  const opening = Promise.withResolvers()
  await page.route(
    origin + '/api/view',
    async (route) => {
      await opening.promise
      await route.continue()
    },
    { times: 1 },
  )
  await page.goto(origin)
  const track = await page.locator('#track').boundingBox()
  const x = track.x + track.width / 2
  const y = track.y + track.height / 2
  if (mobile) await page.touchscreen.tap(x, y)
  else {
    await page.mouse.click(x, y)
    await page.keyboard.press('End')
  }
  opening.resolve()
  await at('04:34')
  await expect(button('Rust replay')).toBeVisible()
  await page.evaluate(() => document.fonts.ready)
  const initial = await page.content()
  assert.doesNotMatch(initial, /44075|44084|ZTF26aaonmha|3367316265315015017/)
  await expect(page.locator('#time').getByText('Synthetic delivery')).toBeInViewport({ ratio: 1 })
  await activate(button('Rust replay'))
  await expect(dialog).toContainText('Delivery times are simulated')
  await dismiss()
  if (mobile) {
    await page.locator('aside .summary').tap()
    for (const name of ['Previous change', 'Next change', 'Evidence']) await checkTouch(name)
  }
  await expect(details).toContainText('20″')
  await open()
  await expect(article('44068')).toContainText('WXT triggered at 12:30:18 UTC')
  await expect(article('44068')).toContainText('WXT · J2000 · 180″')
  await expect(article('44068')).toContainText('RA 149.9260°')
  if (mobile) await checkTouch('View this step')
  await activate(article('44068').getByRole('button', { name: 'View this step' }))
  await at('13:05')
  await activate(button('Next change'))
  await at('04:35')
  await expect(details).toContainText('10″')
  await open()
  await expect(article('44075')).toContainText('RA 149.9287°')
  await expect(article('44075')).toContainText('FXT cone search pending')
  await expect(dialog).not.toContainText(/exposure follows|assumes UTC|subtraction sign/i)
  await expect(article('44075').getByRole('link')).toHaveAttribute(
    'href',
    'https://gcn.nasa.gov/circulars/44075',
  )
  await activate(article('44075').getByRole('button', { name: 'View this step' }))
  await expect(dialog).toHaveCount(0)
  const pending = await page.content()
  assert.doesNotMatch(pending, /44084|ZTF26aaonmha|07:35:25|3367316265315015017/)

  await activate(button('Next change'))
  await at('08:00')
  const proposed = await page.content()
  await expect(details).toContainText('2.68″')
  await expect(details).toContainText('Proposed by position and timing')
  await expect(details.locator('.archiveNote')).toBeVisible()
  await expect(details.locator('.missing')).toHaveCount(3)
  await open()
  await expect(dialog).toContainText('2.6824″')
  await expect(dialog).toContainText('19.699455 ± 0.175448')
  await expect(dialog).toContainText('3367316265315015017')
  await expect(dialog).toContainText('exposure follows all reported WXT trigger times')
  await expect(dialog).toContainText('assumes UTC for the exposure')
  await expect(dialog).toContainText('subtraction sign is unknown')
  await expect(dialog.getByRole('link', { name: 'ZTF / Fink' })).toHaveAttribute(
    'href',
    /^https:\/\/api\.ztf\.fink-portal\.org\/api\/v1\/objects\?objectId=ZTF26aaonmha&/,
  )
  assert.doesNotMatch(await page.content(), /44084|3371321755315015006/)
  for (const kind of ['Reference (Template)', 'Science', 'Difference']) {
    await expect(article('44075')).toContainText(kind + ' · Unverified image')
  }
  await checkSlots(ui, first)
  await dismiss()
  await expect(button('Evidence')).toBeFocused()
  await open()
  await activate(dialog.getByRole('button', { name: 'Open Science' }))
  await expect(dialog).toContainText('Image comparison')
  // Closing a dialog queues a close event. The user can move on before it fires.
  await page.evaluate(() => {
    document.querySelector('#modal').close()
    document.querySelector('#track').focus()
  })
  await expect(page.locator('#modal')).toBeEmpty()
  await expect(page.getByRole('slider')).toBeFocused()
  await page.getByRole('slider').press('ArrowLeft')
  await at('07:59')
  assert.doesNotMatch(await page.content(), /44084|ZTF26aaonmha|07:35:25|3367316265315015017/)
  const cold = await freshPage(browser, width, height)
  const cutoff = Date.parse('2026-03-22T07:59:00Z')
  await cold.page.route(origin + '/api/view', (route) =>
    route.continue({ url: origin + '/api/view?at=' + cutoff }),
  )
  await cold.page.goto(origin)
  await cold.at('07:59')
  await cold.page.evaluate(() => document.fonts.ready)
  if (mobile) await cold.page.locator('aside .summary').tap()
  const visibleState = (view) =>
    view
      .locator('#points, #timeline, #details, #modal')
      .evaluateAll((nodes) => nodes.map((node) => node.outerHTML))
  assert.deepEqual(await visibleState(page), await visibleState(cold.page))
  await cold.close()
  await activate(button('Next change'))
  await at('08:00')
  await activate(button('Next change'))
  await at('23:10')
  await expect(details).toContainText('Supported by a report')
  await expect(details).toContainText('GCN 44084 describes this candidate')
  await open()
  await expect(article('44084')).toContainText('Matching detection 3367316265315015017')
  await expect(dialog.locator('.plot g')).toHaveCount(1)
  await dismiss()
  await activate(button('Previous change'))
  await at('08:00')
  assert.ok((await page.content()) === proposed, 'Rewind must remove the later report and its support')
  await activate(button('Previous change'))
  await at('04:35')
  assert.ok((await page.content()) === pending, 'Rewind must restore the pending view')
  assert.ok(await page.evaluate(() => document.body.scrollWidth <= window.innerWidth))
  await page.reload()
  await at('04:35')
  await page.evaluate(() => document.fonts.ready)
  assert.ok((await page.content()) === pending, 'Reload must restore the pinned view')
  await page.goto(origin)
  await at('04:34')
  await page.evaluate(() => document.fonts.ready)
  assert.ok((await page.content()) === initial, 'Reload must restore the initial view')
  await close()
  console.log('Passed Chromium', width, '×', height)
}

// Only the first JSON response changes. Every cold run gets the real bundle,
// a new storage partition, the same clock, and no access to the other views.
async function coldView(browser, width, height, body, inspect) {
  const ui = await freshPage(browser, width, height)
  const { page, mobile, open, dialog, close } = ui
  const requests = []
  page.on('request', (request) => {
    if (new URL(request.url()).pathname.startsWith('/api/')) {
      requests.push([request.method(), request.url()])
    }
  })
  await page.route(origin + '/api/view', (route) =>
    route.fulfill({ contentType: 'application/json', body }),
  )
  const view = JSON.parse(body)
  await page.goto(origin)
  await expect(page.getByRole('slider')).toHaveAttribute('aria-valuenow', String(view.at))
  await page.evaluate(() => document.fonts.ready)
  const initial = await page.content()
  const viewport = await page.locator('#map').boundingBox()
  let atlas
  if (!inspect) {
    await ui.activate(ui.button('Whole sky'))
    await expect(page.locator('#atlas')).toBeVisible()
    await page.evaluate(
      () =>
        new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))),
    )
    atlas = [
      page.url(),
      await page.locator('#atlas').innerHTML,
      await page.locator('#atlasPlot').boundingBox(),
    ]
    await ui.activate(ui.button('Back to view'))
  }
  let evidence
  if (view.events.length) {
    if (mobile) await page.locator('aside .summary').tap()
    await open()
    evidence = await dialog.innerText()
  }
  const rendered = await page.content()
  if (inspect) await inspect(ui)
  assert.deepEqual(requests, [['GET', origin + '/api/view']])
  await close()
  return { initial, viewport, evidence, rendered, atlas }
}

async function checkControls(browser, width, height, controls) {
  const compare = async ([full, ...variants]) => {
    const cold = await coldView(browser, width, height, full)
    for (const variant of variants) {
      assert.equal(variant, full)
      assert.deepEqual(await coldView(browser, width, height, variant), cold)
    }
    return cold
  }
  const pilot = ['21T13:05', '22T04:35', '22T08:00', '22T23:10']
  for (const [entries, steps] of [
    [controls.time1, pilot],
    [controls.imageTime1, [...pilot, '22T08:05', '26T08:00', '26T08:05'].sort()],
  ]) {
    const times = entries.map(([full]) => JSON.parse(full).at)
    assert.deepEqual(
      times,
      steps.map(march).flatMap((t) => [t - 1, t]),
    )
    for (const rows of entries) await compare(rows)
    console.log(
      'Passed TIME1',
      width,
      '×',
      height,
      times.length,
      'cutoffs with three cold schedules each',
    )
  }

  const pending = await compare(controls.a6[0])
  assert.match(pending.evidence, /GCN 75757/)
  assert.match(pending.evidence, /FXT cone search pending/)
  assert.doesNotMatch(pending.rendered, /ZTFcontrol|0000123|84848/)
  for (const i of [1, 2]) {
    const { rendered, evidence } = await compare(controls.a6[i])
    assert.match(evidence, /ZTFcontrol is 4\.68\d\d″ from the centre, inside/)
    assert.match(evidence, /Detection 0000123/)
    assert.match(rendered, /objects\?objectId=ZTFcontrol&/)
    assert.doesNotMatch(rendered, /ZTF26aaonmha|3367316265315015017|44075|44084/)
    if (i === 1) assert.doesNotMatch(rendered, /84848|Matching detection/)
    else {
      assert.match(evidence, /GCN 84848/)
      assert.match(evidence, /Matching detection 0000123/)
    }
  }
  console.log('Passed A6', width, '×', height, 'three stages in both delivery orders')
}

async function twoEpochs(browser, width, height) {
  const ui = await freshPage(browser, width, height)
  const { page, mobile, activate, button, at, details, article, dialog, open, dismiss, close } = ui
  const step = async (target, action = button('Next change')) => {
    await activate(action)
    await expect(page.getByRole('slider')).toHaveAttribute('aria-valuenow', String(march(target)))
  }
  await page.goto(origin)
  await at('04:34')
  if (mobile) await details.locator('.summary').tap()
  await expect(details).toContainText('synthetic test images')
  await step('22T04:35')
  await step('22T08:00')
  await expect(details.locator('.missing')).toHaveCount(3)
  await open()
  await expect(article('44075')).toContainText('No synthetic image received by this cutoff')
  await activate(dialog.getByRole('button', { name: 'Open Science' }))
  await expect(dialog.locator('.imageReceipt')).toHaveText('No synthetic image received by this cutoff.')
  await expect(dialog).not.toContainText('08:05')
  await dismiss()
  await step('22T08:05')
  await expect(details.locator('.thumb img')).toHaveCount(3)
  // The two labels must be usable even when the receipts are only five minutes apart.
  const marks = page.locator('#milestones')
  const detectionLabel = marks.getByText('ZTF detection', { exact: true })
  if (mobile) {
    const label = await detectionLabel.boundingBox()
    await detectionLabel.tap({ position: { x: label.width / 2, y: label.height - 2 } })
  } else await detectionLabel.click()
  await at('08:00')
  await expect(details.locator('.thumb img')).toHaveCount(0)
  await step('22T08:05')
  await expect(marks.getByText('Synthetic images', { exact: true })).toBeVisible()
  await step('22T23:10')
  await step('26T08:00')
  await expect(details.locator('.missing')).toHaveCount(3)
  await step('26T08:05')
  await open()
  await expect(article('44084')).toContainText('Matching detection ' + first)
  for (const day of [22, 26]) {
    await expect(article('44075')).toContainText(
      'Synthetic test image received ' + day + ' Mar 08:05 UTC',
    )
  }
  const points = dialog.locator('.plot g')
  await expect(article('44075')).toContainText('g-band magnitude changed by -2.075455 mag')
  await dialog.locator('.plot').evaluate((plot) => plot.scrollIntoView({ block: 'center' }))
  for (const point of await points.all()) {
    const box = await point.boundingBox()
    assert.ok(box.width >= 44 && box.height >= 44, `Plot target ${box.width} × ${box.height} CSS px`)
    // Verify that the corners actually hit this point, even over axis labels.
    assert.ok(
      await point.evaluate((node) => {
        const { x, y, width, height } = node.querySelector('circle').getBoundingClientRect()
        return [-21, 21].every((dx) =>
          [-21, 21].every((dy) =>
            node.contains(document.elementFromPoint(x + width / 2 + dx, y + height / 2 + dy)),
          ),
        )
      }),
    )
  }
  const [a, b] = await points.evaluateAll((nodes) =>
    nodes.map((node) => ({
      mag: Number(node.ariaLabel.split(' · ')[1].split(' ')[0]),
      y: Number(node.querySelector('circle').getAttribute('cy')),
      error: node.querySelector('path').getBBox().height,
    })),
  )
  assert.ok(Math.abs(a.mag - b.mag - 2.075455) < 1e-8)
  assert.ok(b.y < a.y && a.error > b.error && b.error > 0)
  await activate(dialog.locator('g[data-point="' + first + '"]'))
  await expect(dialog).toContainText('19.699455 ± 0.175448 mag · g band')
  await expect(details).toContainText('GCN 44084 describes this candidate')
  await dismiss()
  await expect(button('Evidence')).toBeFocused()
  await open()
  await checkSlots(ui, first, 22)
  await activate(dialog.locator('button[data-point="' + second + '"]'))
  await expect(dialog).toContainText('17.624 ± 0.062343374 mag · g band')
  await expect(details).not.toContainText('GCN 44084 describes this candidate')
  await expect(article('44084')).toContainText('Matching detection ' + first)
  await checkSlots(ui, second, 26)
  await step('22T23:10', article('44084').getByRole('button', { name: 'View this step' }))
  await open()
  await expect(dialog.locator('code')).toHaveText(first)
  await expect(dialog.locator('.plot g')).toHaveCount(1)
  assert.ok(!(await page.content()).includes(second))
  await checkSlots(ui, first, 22)
  await dismiss()
  await step('22T08:05', button('Previous change'))
  await step('22T08:00', button('Previous change'))
  await expect(details.locator('.missing')).toHaveCount(3)
  assert.doesNotMatch(await page.content(), /data:image\/png|44084|3371321755315015006/)
  // Hold a seek until the response arrives, then release into the opening window.
  await step('22T08:05')
  await step('22T23:10')
  const track = await page.getByRole('slider').boundingBox()
  const mark = await marks.getByRole('button', { name: /ZTF detection/ }).boundingBox()
  await page.mouse.move(mark.x + mark.width / 2, track.y + track.height * 0.6)
  await page.mouse.down()
  await expect(page.locator('#clock')).toHaveText(/^(07:5[7-9]|08:0[0-3]) UTC$/)
  await page.mouse.up()
  await expect(marks.getByText('GCN 44068')).toBeVisible()
  const needle = await page.locator('.needle').boundingBox()
  assert.ok(Math.abs((needle.x + needle.width / 2 - track.x) / track.width - 0.8) < 0.01)
  await close()
  console.log('Passed two-epoch selection, decoded images and rewind', width, '×', height)
}

async function mediaControls(browser, width, height, controls) {
  const inspect = (body, test) => coldView(browser, width, height, body, test)
  assert.equal(Number(first), Number(adjacent))
  const event = JSON.parse(controls.ambiguous).events[0]
  assert.deepEqual(
    event.detections.map((d) => d.candid),
    [first, adjacent],
  )
  assert.equal(event.reports.at(-1).mention.candid, null)
  await inspect(controls.ambiguous, async (ui) => {
    const { dialog, article, activate } = ui
    await expect(article('44084')).toContainText('No unique detection')
    await expect(article('44075')).toContainText('report match is ambiguous')
    for (const id of [first, adjacent]) {
      await expect(dialog.locator('button[data-point="' + id + '"]')).toContainText(id)
      await expect(dialog.locator('g[data-point="' + id + '"]')).toHaveAccessibleName(new RegExp(id))
      await activate(dialog.locator('button[data-point="' + id + '"]'))
      await expect(dialog.locator('code')).toHaveText(id)
      await checkSlots(ui, id)
    }
  })
  await inspect(controls.bands, async ({ dialog, activate, article }) => {
    const point = (id) => dialog.locator('g[data-point="' + id + '"]')
    await expect(dialog.locator('.plot g')).toHaveCount(3)
    await expect(point(adjacent)).toHaveAccessibleName(/18\.5 r$/)
    await expect(point(first).locator('circle[fill]:not([fill="transparent"])')).toHaveCount(1)
    await expect(point(adjacent).locator('rect[fill]:not([fill="transparent"])')).toHaveCount(1)
    assert.notEqual(
      await point(first).getAttribute('stroke'),
      await point(adjacent).getAttribute('stroke'),
    )
    await activate(point(adjacent))
    await expect(dialog).toContainText('18.5 ± 0.175448 mag · r band')
    await expect(article('44075')).toContainText('g-band magnitude changed by -2.075455 mag')
    await expect(article('44075')).not.toContainText('r-band magnitude changed')
    await expect(dialog.locator('.missing')).toHaveCount(3)
    await expect(article('44084')).toContainText('Matching detection ' + first)
  })
  for (const [i, body] of controls.failures.entries()) {
    await inspect(body, async (ui) => {
      await expect(ui.article('44075')).toContainText('failed its binding check')
      await expect(ui.dialog.locator('.missing')).toHaveCount(1)
      await checkSlots(ui, first, 22, { failed: i })
    })
  }
  console.log('Passed ID1, ambiguity, separate band and isolated image failures', width, '×', height)
}

async function demoLayers(browser, width, height) {
  const { page, mobile, activate, button, at, details, close } = await freshPage(browser, width, height)
  await page.goto(origin)
  await at('08:01')
  const track = await page.getByRole('slider').boundingBox()
  const needle = await page.locator('.needle').boundingBox()
  assert.ok(Math.abs(needle.x + needle.width / 2 - track.x - (track.width * 1441) / 1800) < 2)
  const samples = page.locator('[data-sample]')
  await expect(samples).toHaveCount(8)
  await activate(button('Layers'))
  const layer = page.getByLabel('Sample markers')
  await layer.uncheck()
  await expect(samples).toHaveCount(0)
  await expect(page.locator('.marker.active')).toHaveAttribute('data-event', 'EP260321a')
  await layer.check()
  await page.keyboard.press('Escape')
  await activate(page.locator('[data-sample="DEMO-02"]'))
  if (mobile) await details.locator('.summary').tap()
  await expect(details).toContainText('Simulated marker')
  await expect(details).toContainText('X-ray · RA 129° · Dec 11°')
  await expect(details).not.toContainText('ZTF26aaonmha')
  await activate(button('Browse events'))
  const events = page.locator('#catalog [data-event]')
  await expect(events).toHaveCount(1)
  await activate(events)
  if (mobile) await details.locator('.summary').tap()
  await expect(details.locator('.missing')).toHaveCount(3)
  await activate(page.getByRole('button', { name: /First alert/ }))
  await at('13:02')
  await expect(details).toContainText('20″')
  await expect(details).not.toContainText('ZTF')
  await activate(button('Settings'))
  await activate(button('Reset demo'))
  await at('08:01')
  await expect(samples).toHaveCount(8)
  await close()
  console.log('Passed image-free demo layers, catalogue and clock reset', width, '×', height)
}

async function ztfPreviews(browser, width, height) {
  const ui = await freshPage(browser, width, height)
  const { page, mobile, activate, button, at, details, dialog, dismiss, close } = ui
  await page.goto(origin)
  await at('08:01')
  await expect(details.locator('.thumb img')).toHaveCount(3)
  const initial = await (await fetch(origin + '/api/view')).json()
  // Only the Rust loader reads the optional private layer. Some points may be off screen.
  const ids = new Set(initial.markers.map((m) => m.id))
  const visible = await page
    .locator('[data-sample]')
    .evaluateAll((els) => els.map((el) => el.dataset.sample))
  assert.ok(visible.every((id) => ids.has(id)))
  await activate(button('Layers'))
  await expect(page.getByLabel('Sample markers')).toBeVisible({ visible: ids.size > 0 })
  await page.keyboard.press('Escape')
  await activate(button('Previous change'))
  await at('08:00')
  await activate(button('Previous change'))
  await at('04:35')
  await page.getByRole('slider').press('ArrowLeft')
  await at('04:34')
  await expect(details).not.toContainText('ZTF via Fink')
  await activate(button('Rust replay'))
  await expect(dialog).toContainText('Local ZTF previews')
  await expect(dialog).not.toContainText('synthetic test images')
  await dismiss()
  if (mobile) await details.locator('.summary').tap()
  const step = async (target) => {
    await activate(button('Next change'))
    await expect(page.getByRole('slider')).toHaveAttribute('aria-valuenow', String(march(target)))
  }
  await step('22T04:35')
  await expect(details).not.toContainText('ZTF via Fink')
  await expect(page.locator('img')).toHaveCount(0)
  await step('22T08:00')
  await expect(details.locator('.origin')).toContainText('ZTF via Fink')
  await expect(details.locator('.thumb img')).toHaveCount(3)
  await expect(details).not.toContainText('synthetic test images')
  await step('22T23:10')
  await step('26T08:00')
  await activate(button('Evidence'))
  for (const [id, day] of [
    [second, 26],
    [first, 22],
  ]) {
    await activate(dialog.locator('button[data-point="' + id + '"]'))
    await checkSlots(ui, id, day, { local: true })
  }
  await dismiss()
  await activate(button('Previous change'))
  await at('23:10')
  assert.ok(!(await page.content()).includes(second))
  await activate(button('Previous change'))
  await at('08:00')
  await page.getByRole('slider').press('ArrowLeft')
  await at('07:59')
  await expect(details).not.toContainText('ZTF via Fink')
  assert.ok(!/data:image\/png|ZTF26aaonmha|3367316265315015017/.test(await page.content()))
  await close()
  console.log(
    'Passed both local ZTF trios, exact bytes, dates, selection and rewind',
    width,
    '×',
    height,
  )
}

async function withServer(args, run) {
  const server = spawn(executable, ['--test-port', ...args], {
    stdio: ['ignore', 'pipe', 'inherit'],
    windowsHide: true,
  })
  const exited = once(server, 'exit')
  try {
    const [ready] = await Promise.race([
      once(server.stdout, 'data', { signal: AbortSignal.timeout(10000) }),
      exited,
    ])
    assert.ok(String(ready).includes(origin), 'The isolated Rust server did not start')
    await checkHttp()
    console.log('Passed HTTP scope and asset checks', origin)
    await run()
  } finally {
    server.kill()
    await exited
  }
}

const controls = JSON.parse(
  execFileSync('cargo', ['run', '--quiet', '--locked', '--offline', '--example', 'browser_controls'], {
    encoding: 'utf8',
    windowsHide: true,
  }),
)
const browser = await chromium.launch()
try {
  await withServer(['--irsa'], async () => {
    await irsa(await freshPage(browser, 1280, 800), origin)
    await irsa(await freshPage(browser, 390, 844), origin)
  })
  await withServer(['--ztf', resolve('../../fixtures/ui')], async () => {
    await demoLayers(browser, 1280, 800)
    await demoLayers(browser, 390, 844)
  })
  if (existsSync(resolve(packageDir, 'replay.json'))) {
    await withServer(['--ztf', packageDir], async () => {
      await ztfPreviews(browser, 1280, 800)
      await ztfPreviews(browser, 390, 844)
    })
  } else console.log('Skipped original preview checks. Private .local/demo package absent.')
  await withServer([], async () => {
    await replay(browser, 1280, 800)
    await replay(browser, 390, 844)
    for (const [w, h] of [
      [1280, 800],
      [390, 844],
    ]) {
      await overview(await freshPage(browser, w, h), origin, controls.overview)
      await field(await freshPage(browser, w, h), origin, controls)
    }
  })
  await withServer(['--two-epochs'], async () => {
    for (const [w, h] of [
      [1280, 800],
      [390, 844],
    ]) {
      await controlledReplay(await freshPage(browser, w, h), origin)
      await navigation(await freshPage(browser, w, h), origin)
    }
    await twoEpochs(browser, 1280, 800)
    await twoEpochs(browser, 390, 844)
    await mediaControls(browser, 1280, 800, controls.media)
    await mediaControls(browser, 390, 844, controls.media)
    await checkControls(browser, 1280, 800, controls)
    await checkControls(browser, 390, 844, controls)
  })
} finally {
  await browser.close()
}
