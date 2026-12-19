import { test as base, expect, type Page, type Route } from '@playwright/test'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import type { Snapshot } from '../../src/core/view'

const first = '3367316265315015017',
  last = '3371321755315015006'
const hasImages = existsSync(
  join(process.env.REPLAY_DIR ?? '.local/demo', 'cutouts', first + '_Science.png'),
)
const test = base.extend<{ isolateNetwork: void }>({
  isolateNetwork: [
    async ({ page, baseURL }, use) => {
      const origin = new URL(baseURL!).origin
      const errors: string[] = []
      page.on('pageerror', (err) => errors.push(err.message))
      page.on('console', (msg) => {
        if (msg.type() === 'error') errors.push(msg.text())
      })
      await page.route('**/*', (r) => {
        const url = new URL(r.request().url())
        if (url.origin === origin) return r.continue()
        errors.push('External request ' + url.hostname)
        return r.abort()
      })
      await page.clock.install({ time: new Date('2031-02-03T19:23:00Z') })
      await use()
      expect(errors).toEqual([])
    },
    { auto: true },
  ],
})
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })
async function start(page: Page) {
  await page.goto('/')
  await expect(page.locator('#clock')).toHaveText('08:01 UTC')
  await expect(page.locator('#demo')).toHaveText('Rust replay')
  await page.evaluate(() => document.fonts.ready)
}
async function jump(page: Page, iso: string) {
  await page.locator('#dateBtn').click()
  await page.locator('#utc').fill(iso)
  await button(page, 'Go to time').click()
  await expect(page.getByRole('slider')).toHaveAttribute('aria-valuenow', String(Date.parse(iso + 'Z')))
}
async function images(page: Page, candid: string, enlargedDifference = false) {
  const imgs = page.locator(enlargedDifference ? 'dialog .enlarged img' : 'aside .strip img')
  if (!hasImages) {
    await expect(page.locator('aside .missing')).toHaveCount(3)
    return
  }
  const kinds = enlargedDifference ? ['Difference'] : ['Template', 'Science', 'Difference']
  await expect(imgs).toHaveCount(kinds.length)
  // Rust embeds the cutouts in the snapshot. Match the displayed bytes to the
  // requested exposure at the current cutoff without printing private images.
  const at = await page.locator('#track').getAttribute('aria-valuenow')
  const response = await page.request.get('/api/view?at=' + at, { maxRedirects: 0 })
  const view: Snapshot = await response.json()
  expect(view.source).toBe('rust-ztf')
  const point = view.events[0].detections.find((d) => d.candid === candid)
  for (const [i, kind] of kinds.entries()) {
    const expected = point?.cutouts.find((slot) => slot.kind === kind)?.src
    expect(expected?.startsWith('data:image/png;base64,')).toBe(true)
    expect((await imgs.nth(i).getAttribute('src')) === expected).toBe(true)
    await expect(imgs.nth(i)).toHaveJSProperty('naturalWidth', 63)
  }
}

test('a response without a dataset cannot open an unversioned replay', async ({ page }) => {
  await page.route(
    '/api/view',
    async (route) => {
      const response = await route.fetch({ maxRedirects: 0 })
      const data: Partial<Snapshot> = await response.json()
      delete data.source
      delete data.revision
      await route.fulfill({ response, json: data })
    },
    { times: 1 },
  )
  await page.goto('/')
  await expect(page.getByRole('alert')).toBeVisible()
  await expect(page.locator('#clock')).toBeEmpty()
  await expect(page.locator('body')).not.toContainText('ZTF26aaonmha')
  await button(page, 'Retry').click()
  await expect(page.locator('#clock')).toHaveText('08:01 UTC')
  await expect(page.locator('#demo')).toHaveText('Rust replay')
})

test('a preview path never triggers a separate image request', async ({ page }) => {
  const requests: string[] = []
  page.on('request', (r) => {
    if (r.resourceType() === 'image') requests.push(new URL(r.url()).pathname)
  })
  await page.route('/api/view', async (route) => {
    const response = await route.fetch({ maxRedirects: 0 })
    const view: Snapshot = await response.json()
    view.events[0].detections[0].cutouts[0].src = '/preview.png'
    await route.fulfill({ response, json: view })
  })
  await start(page)
  await button(page, 'Open Reference').click()
  await expect(page.locator('dialog .enlarged')).toHaveText('Image unavailable')
  expect(requests).toEqual([])
})

test('rewind removes optical evidence and a pointer seek restores it exactly once', async ({ page }) => {
  await start(page)
  const ruler = page.getByRole('slider')
  const sky = page.locator('.marker.active')
  const before = await sky.boundingBox()
  await expect(page.locator('aside')).toContainText('2.68″')
  await images(page, first)
  await ruler.press('ArrowLeft')
  await ruler.press('ArrowLeft')
  await expect(page.locator('#clock')).toHaveText('07:59 UTC')
  await expect(page.locator('body')).not.toContainText('ZTF26aaonmha')
  await expect(
    page.locator('img,[src*="cutouts"],[href*="fink"],[aria-label*="Optical candidate"]'),
  ).toHaveCount(0)
  expect(await sky.boundingBox()).toEqual(before)
  await page.getByRole('combobox').fill('ZTF26')
  await expect(page.locator('#results')).toContainText('No matching')
  await page.keyboard.press('Escape')
  await ruler.press('ArrowRight')
  await expect(page.locator('#clock')).toHaveText('08:00 UTC')
  await expect(page.locator('.candidate')).toHaveCount(1)
  await ruler.press('+')
  await ruler.press('+')
  const box = (await ruler.boundingBox())!
  const cursor = (await page.locator('.needle').boundingBox())!
  await page.mouse.move(cursor.x + 1.5, box.y + box.height * 0.43)
  await page.mouse.down()
  await page.mouse.move(cursor.x + 1.5 - (box.width * 2) / 450, box.y + box.height * 0.43)
  await page.mouse.up()
  await expect(page.locator('#clock')).toHaveText('07:58 UTC')
  await expect(page.locator('aside img')).toHaveCount(0)
  await button(page, 'Next change').click()
  await expect(page.locator('#clock')).toHaveText('08:00 UTC')
  await images(page, first)
})
test('zoom, failed seeks and dialogs stay on the last confirmed snapshot', async ({ page }) => {
  await start(page)
  const ruler = page.getByRole('slider')
  const at = await ruler.getAttribute('aria-valuenow')
  const earlier = Date.parse('2026-03-22T07:59Z')
  const url = '/api/view?at=' + earlier
  for (const fail of [true, false]) {
    let release!: () => void
    const hold = new Promise<void>((resolve) => {
      release = resolve
    })
    await page.route(
      url,
      async (route) => {
        await hold
        if (fail) await route.fulfill({ contentType: 'application/json', body: 'truncated' })
        else await route.continue()
      },
      { times: 1 },
    )
    const pending = page.waitForRequest(url)
    await page.locator('#dateBtn').click()
    await page.locator('#utc').fill('2026-03-22T07:59')
    await button(page, 'Go to time').click()
    await pending
    await ruler.press('+')
    await expect(ruler).toHaveAttribute('aria-valuenow', at!)
    await expect(page.locator('#clock')).toHaveText('08:01 UTC')
    await expect(page.locator('.candidate')).toHaveCount(1)
    if (!fail) {
      await button(page, 'Evidence').click()
      await expect(page.locator('dialog')).toContainText(first)
    }
    release()
    if (fail) {
      await expect(page.getByRole('alert')).toBeVisible()
      await ruler.press('-')
      await expect(page.locator('#clock')).toHaveText('08:01 UTC')
      await expect(ruler).toHaveAttribute('aria-valuenow', at!)
    }
  }
  await expect(page.locator('#clock')).toHaveText('07:59 UTC')
  await expect(page.locator('dialog')).toBeEmpty()
  await expect(page.locator('body')).not.toContainText('ZTF26aaonmha')
  await expect(page.locator('img,[src*="cutouts"]')).toHaveCount(0)
})
test('cutoffs, control points, report and older observation remain distinct', async ({ page }) => {
  await start(page)
  await jump(page, '2026-03-21T13:01')
  await expect(page.locator('aside')).toBeHidden()
  await expect(page.locator('.marker.active')).toHaveCount(0)
  await page.getByRole('slider').press('ArrowRight')
  await expect(page.locator('aside')).toContainText('20″')
  await jump(page, '2026-03-22T04:34')
  await expect(page.locator('aside')).toContainText('149.9260°')
  await page.getByRole('slider').press('ArrowRight')
  await expect(page.locator('aside')).toContainText('149.9287°')
  await expect(page.locator('aside')).toContainText('10″')
  await jump(page, '2026-03-22T23:10')
  await expect(page.locator('aside')).toContainText('GCN 44084')
  await button(page, 'Evidence').click()
  await expect(page.locator('.plot g')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await page.getByRole('slider').press('End')
  await expect(page.locator('#date')).toHaveText('26 Mar 2026')
  await images(page, last)
  await button(page, 'Evidence').click()
  await expect(page.locator('.plot g')).toHaveCount(2)
  await page.locator('.plot g').first().click()
  await expect(page.locator('dialog')).toContainText('19.699455 ± 0.175448')
  await page.locator('dialog').getByRole('button', { name: 'Open Science' }).click()
  await expect(page.locator('dialog')).toContainText(first)
  await button(page, 'Difference').click()
  if (hasImages) await images(page, first, true)
  await page.keyboard.press('Escape')
  await images(page, first)
  await jump(page, '2026-03-22T07:59')
  await expect(page.locator('body')).not.toContainText(last)
  await expect(page.locator('body')).not.toContainText(first)
})
test('map, catalogue, saved event, keyboard search, field and reset', async ({ page }) => {
  await start(page)
  await button(page, 'Save event').click()
  await page.reload()
  for (const tab of ['Events', 'Saved']) {
    await button(page, tab).click()
    await button(page, 'Settings').focus()
    await page.keyboard.press('Tab')
    await expect(page.locator('#catalog [data-event]')).toBeFocused()
  }
  await page.keyboard.press('Enter')
  await expect(page.locator('.marker.active')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(page.locator('aside')).toBeHidden()
  await page.locator('.marker.active').click()
  await expect(page.locator('aside')).toBeVisible()
  await button(page, 'Layers').click()
  await page.getByLabel('Sample markers').uncheck()
  await expect(page.locator('[data-sample]')).toHaveCount(0)
  await page.getByLabel('Illustrative sky').uncheck()
  await expect(page.locator('#credit')).toBeHidden()
  await page.getByLabel('Sample markers').check()
  await page.keyboard.press('Escape')
  await page.locator('[data-sample]').first().click()
  await expect(page.locator('aside')).toContainText('Simulated marker')
  const input = page.getByRole('combobox')
  await input.fill('ztf26')
  await input.press('ArrowDown')
  await input.press('Enter')
  await button(page, 'Zoom to field').click()
  const ring = page.locator('.errorRing')
  await expect(ring).toBeVisible()
  const size = (await ring.boundingBox())!.width
  const gridPixels = () =>
    page.locator('#sky').evaluate((el: HTMLCanvasElement) =>
      el
        .getContext('2d')!
        .getImageData(0, 0, el.width, el.height)
        .data.some((value) => value !== 0),
    )
  await expect.poll(gridPixels).toBe(true)
  await button(page, 'Layers').click()
  await page.getByLabel('Coordinate grid').uncheck()
  await expect.poll(gridPixels).toBe(false)
  await page.getByLabel('Coordinate grid').check()
  await expect.poll(gridPixels).toBe(true)
  await page.keyboard.press('Escape')
  await button(page, 'Zoom in').click()
  await expect.poll(() => ring.evaluate((el) => el.getBoundingClientRect().width)).toBeGreaterThan(size)
  await expect(page.locator('aside')).toContainText('2.68″')
  await button(page, 'Overview').click()
  await button(page, 'Settings').click()
  await button(page, 'Reset demo').click()
  await expect(page.locator('#credit')).toHaveText('Illustrative sky')
  await expect(page.locator('#clock')).toHaveText('08:01 UTC')
})
test('a wide initial field keeps east left and north up', async ({ page }) => {
  await page.route('/api/view', async (route) => {
    const response = await route.fetch({ maxRedirects: 0 })
    await route.fulfill({ json: { ...(await response.json()), fov: 270 } })
  })
  await start(page)
  const source = (await page.locator('.marker.active').boundingBox())!
  const northEast = (await page.locator('[data-sample="DEMO-04"]').boundingBox())!
  expect(northEast.x).toBeLessThan(source.x)
  expect(northEast.y).toBeLessThan(source.y)
})
test('step labels, playback and reset use one UTC clock', async ({ page }) => {
  await start(page)
  await page.getByText('First alert', { exact: true }).click()
  await expect(page.locator('#clock')).toHaveText('13:02 UTC')
  await jump(page, '2026-03-22T07:59')
  const speed = button(page, 'Playback speed')
  await speed.press('Enter')
  await expect(speed).toHaveAttribute('aria-expanded', 'true')
  await expect(page.locator('[data-speed="0.1"]')).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(speed).toBeFocused()
  await expect(speed).toHaveAttribute('aria-expanded', 'false')
  await page.clock.pauseAt(new Date('2031-02-03T19:24:00Z'))
  await button(page, 'Play').click()
  await page.clock.runFor(150)
  await expect(page.locator('#clock')).toHaveText('07:59 UTC')
  await page.clock.runFor(50)
  await expect(page.locator('#clock')).toHaveText('08:00 UTC')
  await expect(page.locator('.candidate')).toContainText('Optical candidate')
  await button(page, 'Pause').click()
  await page.clock.runFor(1000)
  await expect(page.locator('#clock')).toHaveText('08:00 UTC')
  await page.clock.resume()
  await page.locator('#demo').click()
  await button(page, 'Reset demo').click()
  await expect(page.locator('#clock')).toHaveText('08:01 UTC')
})
test('play waits for the seek and a paused frame cannot replace open evidence', async ({ page }) => {
  await start(page)
  await page.clock.pauseAt(new Date('2031-02-03T19:24:00Z'))
  const delay = async (time: string) => {
    const url = '/api/view?at=' + Date.parse('2026-03-22T' + time + 'Z')
    let release!: () => void
    const hold = new Promise<void>((done) => {
      release = done
    })
    await page.route(
      url,
      async (route) => {
        await hold
        await route.continue()
      },
      { times: 1 },
    )
    return { release, requested: page.waitForRequest(url), delivered: page.waitForResponse(url) }
  }
  const back = await delay('07:59')
  await page.locator('#dateBtn').click()
  await page.locator('#utc').fill('2026-03-22T07:59')
  await button(page, 'Go to time').click()
  await back.requested
  await button(page, 'Play').click()
  await page.clock.runFor(250)
  await expect(page.locator('#clock')).toHaveText('08:01 UTC')
  back.release()
  await back.delivered
  await expect(page.locator('#clock')).toHaveText('07:59 UTC')
  await page.clock.runFor(32)
  await expect(page.locator('#clock')).toHaveText('08:00 UTC')
  const advance = await delay('08:01')
  await page.clock.runFor(16)
  await advance.requested
  await button(page, 'Pause').click()
  await button(page, 'Evidence').click()
  advance.release()
  await (await advance.delivered).finished()
  await page.waitForLoadState('networkidle')
  await page.clock.runFor(500)
  await expect(page.locator('dialog')).toContainText(first)
  await expect(page.locator('#clock')).toHaveText('08:00 UTC')
})
test('a late image response cannot restore an earlier selection', async ({ page }) => {
  test.skip(!hasImages, 'Requires the private local image package')
  const target = '/api/view?at=' + Date.parse('2026-03-26T08:00Z')
  let intercept!: (route: Route) => void
  const pending = new Promise<Route>((resolve) => {
    intercept = resolve
  })
  await page.route(target, intercept, { times: 1 })
  await start(page)
  await page.getByRole('slider').press('End')
  const route = await pending
  const response = await route.fetch({ maxRedirects: 0 })
  expect(response.ok()).toBe(true)
  const view: Snapshot = await response.json()
  const observation = view.events[0].detections.find((d) => d.candid === last)
  expect(observation?.cutouts.some((c) => c.src?.startsWith('data:image/png;base64,'))).toBe(true)
  await jump(page, '2026-03-22T07:59')
  await route.fulfill({ response })
  await page.waitForLoadState('networkidle')
  await expect(page.locator('img')).toHaveCount(0)
  await expect(page.locator('aside')).not.toContainText('ZTF')
})
test('panning keeps the camera while playing and recenter returns to the selected source', async ({
  page,
}) => {
  await start(page)
  const marker = page.locator('.marker.active')
  const x = () => marker.evaluate((el) => el.getBoundingClientRect().x)
  const drawn = () =>
    page.evaluate(() => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())))
  const startX = await x()
  await page.mouse.move(400, 370)
  await page.mouse.down()
  await page.mouse.move(475, 370, { steps: 4 })
  await page.mouse.up()
  await drawn()
  await expect.poll(x).toBeGreaterThan(startX + 45)
  const moved = await x()
  await button(page, 'Next change').click()
  await expect(page.locator('#clock')).toHaveText('23:10 UTC')
  expect(await x()).toBeCloseTo(moved, 0)
  await button(page, 'Recenter').click()
  await expect.poll(x).toBeCloseTo(startX, 0)
  await page.mouse.move(startX + 22, 405)
  await page.mouse.wheel(0, -100)
  await expect.poll(x).toBeCloseTo(startX, 0)
  await page.keyboard.press('Escape')
  await jump(page, '2026-03-21T13:01')
  await button(page, 'Recenter').click()
  await drawn()
  const sample = page.locator('[data-sample="DEMO-04"]')
  const before = (await sample.boundingBox())!
  await page.locator('#map').press('ArrowLeft')
  await drawn()
  const after = await sample.boundingBox()
  expect(after!.x).toBeGreaterThan(before.x + 50)
  await page.getByRole('slider').press('ArrowRight')
  await expect(page.locator('#clock')).toHaveText('13:02 UTC')
  expect(await sample.boundingBox()).toEqual(after)
})

test.describe('phone in another time zone', () => {
  test.use({
    timezoneId: 'Asia/Tokyo',
    hasTouch: true,
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 2,
  })
  test('touch seek and collapsed sheet keep the same clock', async ({ page }) => {
    await start(page)
    const r = (await page.getByRole('slider').boundingBox())!
    const needle = (await page.locator('.needle').boundingBox())!
    expect(Math.abs(needle.x + needle.width / 2 - r.x - r.width * 0.800556)).toBeLessThan(2)
    const dot = (await page.locator('.milestone').first().boundingBox())!
    await page.touchscreen.tap(dot.x + dot.width / 2 + 3, dot.y + dot.height + 3)
    await expect(page.locator('#clock')).toHaveText('13:02 UTC')
    await page.touchscreen.tap(r.x + r.width * 0.5, r.y + r.height * 0.54)
    await expect(page.locator('#clock')).toHaveText('23:00 UTC')
    await page.locator('.summary').tap()
    await expect(page.locator('aside dl')).toContainText('20″')
    await page.locator('.summary').tap()
    await page.locator('#demo').tap()
    await button(page, 'Reset demo').tap()
    await expect(page.locator('#clock')).toHaveText('08:01 UTC')
  })
})

test('ruler alignment and phone sheet survive viewport and timezone changes', async ({ page }) => {
  await start(page)
  for (const [width, height] of [
    [1672, 941],
    [1440, 900],
    [1280, 720],
    [820, 1180],
    [390, 844],
    [360, 800],
  ]) {
    await page.setViewportSize({ width, height })
    const box = (await page.getByRole('slider').boundingBox())!
    const needle = (await page.locator('.needle').boundingBox())!
    expect(Math.abs(needle.x + needle.width / 2 - box.x - box.width * 0.800556)).toBeLessThan(2)
    expect(await page.evaluate(() => document.body.scrollWidth)).toBeLessThanOrEqual(width)
    await expect(button(page, 'Play')).toBeInViewport()
    await expect(page.locator('.marker.active')).toBeInViewport()
    if (width <= 1000) {
      if (width === 390) {
        const marker = page.locator('.marker.active')
        const before = (await marker.boundingBox())!
        await page.mouse.move(110, 290)
        await page.mouse.down()
        await page.mouse.move(110, 410, { steps: 4 })
        await page.mouse.up()
        await expect
          .poll(() => marker.evaluate((el) => el.getBoundingClientRect().y))
          .toBeGreaterThan(before.y + 90)
      }
      await page.locator('.summary').click()
      await expect(page.locator('aside .strip')).toBeVisible()
      await expect(page.locator('.marker.active')).toBeInViewport({ ratio: 1 })
      await page.locator('.marker.active').click({ trial: true })
      await button(page, 'Evidence').click()
      await expect(page.locator('dialog')).toContainText('07:35:25 UTC')
      await page.keyboard.press('Escape')
      await page.locator('.summary').click()
    }
  }
})
