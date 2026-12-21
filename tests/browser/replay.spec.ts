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

for (const width of [1280, 390]) {
  test(`replay clocks keep the exact case prefix through links and Back at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 800 })
    await start(page)
    const policy = page.locator('#policy')
    const select = async (label: string) => {
      await button(page, 'Replay mode').press('Enter')
      await button(page, label).click()
      await expect(page.locator('#delivery')).toHaveText(label)
    }
    const params = () => new URLSearchParams(new URL(page.url()).hash.slice(5))
    await select('Strict public')
    await expect(policy).toContainText('44075')
    await expect(policy).toContainText(/version/i)
    await expect(policy).not.toContainText('44084')
    await expect(page.locator('.marker,img,#details article')).toHaveCount(0)
    expect((await page.content()) + page.url()).not.toMatch(
      /EP260321a|ZTF26aaonmha|149\.9287|data:image\/png/,
    )
    await button(page, 'Previous change').click()
    await expect(page.getByRole('slider')).toHaveAttribute('aria-valuenow', '1774153952742')
    await select('Strict received')
    await expect(policy).toContainText(/capture/i)
    await expect(policy).not.toContainText('44075')
    await select('Archive reconstruction')
    await expect(policy).toContainText(/bias/i)
    await button(page, 'Events').click()
    const catalog = page.locator('#catalog')
    await expect(catalog.locator('[data-event]')).toContainText('13:01:43.196 UTC')
    await catalog.getByLabel('Through · UTC').fill('2026-03-21T13:01:43.196')
    await button(page, 'Apply filters').click()
    await expect(catalog.locator('[data-event]')).toHaveCount(1)
    await button(page, 'Sky Map').click()
    await expect(page.locator('#details')).toContainText('10″')
    await expect(page.locator('#details')).not.toContainText('ZTF26')
    await button(page, 'Next change').click()
    await expect(page.locator('#details')).toContainText('2.68″')
    expect(params().get('ns')).toBe('222720')
    const exact = page.url()
    await button(page, 'Observations').click()
    await expect(page.locator('#fixedCutoff')).toContainText('07:35:25.002222720')
    await page.reload()
    await expect(page.locator('#details')).toContainText('2.68″')
    expect(params().get('observedNs')).toBe('222720')
    await page.getByRole('slider').press('Home')
    await expect(page.locator('#details')).not.toContainText('2.68″')
    await page.getByRole('slider').press('End')
    await expect(page.locator('#details')).toContainText('2.68″')
    expect(params().get('ns')).toBe('222720')
    if (width === 390) await page.locator('.summary').click()
    await button(page, 'Evidence').click()
    await expect(page.locator('#modal')).toContainText('07:35:25.002222720')
    await expect(page.locator('#modal')).not.toContainText(/received|synthetic/i)
    await button(page, 'Open Science').last().click()
    await expect(page.locator('#modal')).toContainText(/unavailable|unknown/i)
    await expect(page.locator('img')).toHaveCount(0)
    await page.keyboard.press('Escape')
    expect(await page.evaluate(() => document.body.scrollWidth <= innerWidth)).toBe(true)
    await page.goto(exact)
    await expect(page.locator('#fixedCutoff')).toBeHidden()
    await expect(page.locator('#clock')).toHaveText('07:35:25.002222720 UTC')
    await select('Strict public')
    await expect(policy).toContainText('44075')
    await page.goBack()
    await expect(page.locator('#details')).toContainText('2.68″')
    expect(params().get('mode')).toBe('reconstruction')
    expect(params().get('ns')).toBe('222720')
  })
}

test('a clock switch drops pending pixels, saved search, field and future-only links', async ({
  page,
}) => {
  await start(page)
  await button(page, 'Save event').click()
  await button(page, 'Zoom to field').click()
  await page.getByRole('combobox').fill('ZTF26')
  await page.keyboard.press('Escape')
  const saved = new URLSearchParams(new URL(page.url()).hash.slice(5))
  const end = Date.parse('2026-03-26T08:00Z')
  let release!: (route: Route) => void
  const pending = new Promise<Route>((resolve) => {
    release = resolve
  })
  await page.route('/api/view?at=' + end + '&**', release, { times: 1 })
  await page.getByRole('slider').press('End')
  const request = await pending
  const response = await request.fetch()
  await button(page, 'Replay mode').click()
  await button(page, 'Strict received').click()
  await expect(page.locator('#delivery')).toHaveText('Strict received')
  await request.fulfill({ response })
  await page.waitForLoadState('networkidle')
  await button(page, 'Saved').click()
  await expect(page.locator('#catalog [data-event]')).toHaveCount(0)
  await expect(page.getByRole('combobox', { name: 'Find an event' })).toHaveValue('')
  const hidden = async () => {
    expect(
      /EP260321a|ZTF26|149\.9287|data:image\/png|[?&](?:fov|field|q|candid|event|position)=/.test(
        page.url() + (await page.content()),
      ),
    ).toBe(false)
  }
  await hidden()
  saved.set('mode', 'strict')
  saved.set('clock', 'public')
  saved.set('image', '1')
  let canonical = ''
  for (const name of ['EP260321a', 'missing']) {
    saved.set('event', name)
    await page.goto('/#sky?' + saved)
    await expect(page.locator('#delivery')).toHaveText('Strict public')
    await expect(page.locator('#catalog')).toBeVisible()
    await expect(page).not.toHaveURL(/event=/)
    await hidden()
    if (canonical) expect(page.url()).toBe(canonical)
    canonical = page.url()
  }
})

test('a broken clock snapshot cannot relabel a confirmed exposure', async ({ page }) => {
  await start(page)
  await jump(page, '2026-03-22T08:05')
  for (const field of ['notices', 'milestones', 'mixed', 'future', 'publicOnly'] as const) {
    await page.route(
      '/api/view?**',
      async (route) => {
        const response = await route.fetch()
        const data: Partial<Snapshot> = await response.json()
        if (field === 'mixed') {
          const synthetic: Snapshot = await (await page.request.get('/api/view?at=' + data.at)).json()
          data.events = synthetic.events
        } else if (field === 'future') {
          data.notices = [{ circularId: '44084', publishedAt: 1774220780415 }]
        } else if (field === 'publicOnly') {
          data.notices = [{ circularId: '44068', publishedAt: 1774098103196 }]
        } else delete data[field]
        await route.fulfill({ response, json: data })
      },
      { times: 1 },
    )
    await button(page, 'Replay mode').click()
    await button(page, field === 'future' ? 'Strict public' : 'Strict received').click()
    await expect(page.getByRole('alert'), field).toBeVisible()
    await expect(page.locator('#delivery')).toHaveText('Synthetic delivery')
    await expect(page.locator('#clock')).toHaveText('08:05 UTC')
    await expect(page.locator('#details')).toContainText('2.68″')
    await images(page, first)
  }
  await button(page, 'Retry').click()
  await expect(page.locator('#delivery')).toHaveText('Strict received')
  await expect(page.locator('img,.candidate')).toHaveCount(0)
  // A malformed nested exposure can also fail after the ruler changed.
  await page.route(
    '/api/view?**',
    async (route) => {
      const response = await route.fetch()
      const data: Snapshot = await response.json()
      Reflect.deleteProperty(data.events[0].detections[0], 'cutouts')
      await route.fulfill({ response, json: data })
    },
    { times: 1 },
  )
  await button(page, 'Replay mode').click()
  await button(page, 'Archive reconstruction').click()
  await expect(page.getByRole('alert')).toBeVisible()
  await expect(page.locator('#delivery')).toBeEmpty()
  await expect(page.locator('#clock')).toBeEmpty()
  await expect(page.locator('img,.candidate,.milestone,.marker')).toHaveCount(0)
  await button(page, 'Retry').click()
  await expect(page.locator('#delivery')).toHaveText('Strict received')
})

test('a step cannot move against its direction on either clock axis', async ({ page }) => {
  await start(page)
  const substitute = async (buttonName: string, changes: Record<string, string>) => {
    const pinned = page.url()
    await page.route(
      '/api/view?**',
      async (route) => {
        const url = new URL(route.request().url())
        url.searchParams.delete('step')
        for (const [key, value] of Object.entries(changes)) url.searchParams.set(key, value)
        const response = await route.fetch({ url: url.href })
        await route.fulfill({ response })
      },
      { times: 1 },
    )
    await button(page, buttonName).click()
    await expect(page.getByRole('alert')).toBeVisible()
    expect(page.url()).toBe(pinned)
  }
  await button(page, 'Replay mode').click()
  await button(page, 'Strict public').click()
  await expect(page.locator('#delivery')).toHaveText('Strict public')
  await button(page, 'Previous change').click()
  await expect(page.locator('#clock')).toHaveText('04:32:32.742 UTC')
  await substitute('Previous change', { at: '1774220780415' })
  await expect(page.locator('#policy')).not.toContainText('44084')
  await button(page, 'Replay mode').click()
  await button(page, 'Archive reconstruction').click()
  await expect(page.locator('#delivery')).toHaveText('Archive reconstruction')
  await button(page, 'Next change').click()
  await expect(page.locator('#clock')).toHaveText('07:35:25.002222720 UTC')
  await substitute('Next change', { ns: '222719' })
  await button(page, 'Observations').click()
  await expect(page.locator('#fixedCutoff')).toBeVisible()
  await substitute('Next change', { observedNs: '222719' })
  await expect(page.locator('#details')).toContainText('2.68″')
  await button(page, 'Retry').click()
  await expect(page.getByRole('alert')).toBeHidden()
  await expect(page.locator('#clock')).toHaveText('07:35:25.002222720 UTC')
})

test('relative movement and elapsed times preserve exact exposure ticks', async ({ page }) => {
  await start(page)
  await button(page, 'Replay mode').click()
  await button(page, 'Archive reconstruction').click()
  await expect(page.locator('#delivery')).toHaveText('Archive reconstruction')
  await button(page, 'Previous change').click()
  const ruler = page.getByRole('slider')
  const clock = page.locator('#clock')
  await expect(clock).toHaveText('07:35:25.002222720 UTC')
  await ruler.press('ArrowRight')
  await expect(clock).toHaveText('07:36:25.002222720 UTC')
  await ruler.press('ArrowLeft')
  await expect(clock).toHaveText('07:35:25.002222720 UTC')
  await expect(page.locator('#details')).toContainText('2.68″')
  await jump(page, '2026-03-22T07:35:25.002')
  await expect(page.locator('#details')).not.toContainText('2.68″')
  await button(page, 'Skip to next change').click()
  await expect(page.locator('#elapsed')).toHaveText('+0.00022272s')
  await page.clock.pauseAt(new Date('2031-02-03T19:24:00Z'))
  await button(page, 'Play').click()
  await page.clock.runFor(32)
  await expect(clock).toHaveText('07:36:25.002222720 UTC')
  await button(page, 'Pause').click()
  await page.clock.resume()
})

test('a pin using the former millisecond exposure rule cannot silently lose its image', async ({
  page,
}) => {
  const revision = hasImages ? 'z1' : 'd1'
  const overview = '/#sky?set=rust-ztf&at=1774166700000'
  await page.goto(
    overview +
      '&revision=' +
      revision +
      '&mode=synthetic&clock=received&axis=observation&observed=1774164925002&view=map&event=EP260321a&position=44075%2F1&candid=' +
      first +
      '&image=1',
  )
  await expect(page.locator('#datasetPicker')).toBeVisible()
  await expect(page.locator('img,.candidate')).toHaveCount(0)
  await page.goto(overview)
  await expect(page.locator('#clock')).toHaveText('08:05 UTC')
  await expect(page.locator('#datasetPicker')).toHaveCount(0)
})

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
  await page.getByRole('combobox').focus()
  await expect(page.getByRole('combobox')).toHaveValue('ZTF26')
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
  const url = '/api/view?at=' + earlier + '&**'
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
test('a collapsed ruler forgets old milestones and rebuilds at the same width', async ({ page }) => {
  const phone = { width: 390, height: 844 }
  await page.setViewportSize(phone)
  await start(page)
  await button(page, 'Events').click()
  await page.getByLabel('Name or alias').fill('EP')
  await button(page, 'Apply filters').click()
  const marks = page.locator('#milestones')
  await expect(marks).toContainText('Optical candidate')
  await page.setViewportSize({ width: 320, height: 500 })
  expect(await page.locator('#track').evaluate((el) => el.clientWidth)).toBe(0)
  await page.locator('#dateBtn').click()
  await page.locator('#utc').fill('2026-03-22T07:59')
  await button(page, 'Go to time').click()
  await expect(page.locator('#clock')).toHaveText('07:59 UTC')
  await expect(marks).toBeEmpty()
  await expect(page.locator('#ticks')).toBeEmpty()
  await page.setViewportSize(phone)
  await expect(marks.locator('button')).toHaveCount(2)
  await expect(marks).toContainText('Position refined')
  await expect(page.locator('#ticks')).not.toBeEmpty()
  expect(await page.content()).not.toContain('Optical candidate')
  await button(page, 'Next change').click()
  await expect(marks).toContainText('Optical candidate')
})

test('leaving mobile quick search with Tab uncovers the focused control', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await start(page)
  await button(page, 'Events').click()
  const toggle = button(page, 'Search')
  const input = page.getByRole('combobox', { name: 'Find an event' })
  await toggle.click()
  await input.fill('EP')
  await input.press('Tab')
  await expect(page.getByRole('option', { name: /EP260321a/ })).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(toggle).toBeFocused()
  await expect(input).toBeHidden()
  await page.keyboard.press('Tab')
  await expect(button(page, 'Settings')).toBeFocused()
  await toggle.press('Enter')
  await input.press('Shift+Tab')
  await expect(button(page, 'Saved')).toBeFocused()
  await expect(input).toBeHidden()
})

test('a hidden X-ray layer returns keyboard focus to the selected event row', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await start(page)
  await button(page, 'Layers').click()
  await page.getByLabel('X-ray', { exact: true }).uncheck()
  await page.keyboard.press('Escape')
  await button(page, 'Events').click()
  const row = page.locator('#catalog [data-event]')
  await row.press('Enter')
  await expect(page.locator('aside')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(row).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(page.locator('#map')).toBeFocused()
})

test('a hidden field cannot carry a later scale through a rewind', async ({ page }) => {
  await start(page)
  await button(page, 'Zoom to field').click()
  await expect(page.locator('#fieldScale')).toBeVisible()
  const hidden = await page.addStyleTag({ content: '#map { display:none !important }' })
  await jump(page, '2026-03-22T04:34')
  await expect(page.locator('aside')).toContainText('20″')
  expect(page.url()).not.toMatch(/[&?](?:scale|field|fov)=/)
  await hidden.evaluate((el) => el.parentNode?.removeChild(el))
  await expect(page.locator('.marker.active')).toBeVisible()
  await expect(page.locator('#fieldScale')).toBeHidden()
})

test('an empty name search survives reload without pinning a later alias', async ({ page }) => {
  await start(page)
  await jump(page, '2026-03-22T07:59')
  await button(page, 'Events').click()
  const catalog = page.locator('#catalog')
  const query = catalog.getByLabel('Name or alias')
  await query.fill('ZTF26aaonmha')
  await button(page, 'Apply filters').click()
  await expect(catalog.getByRole('status')).toContainText('0 of 1')
  expect(page.url()).not.toContain('ZTF26')
  await page.reload()
  await expect(catalog.getByRole('status')).toContainText('0 of 1')
  expect(await page.content()).not.toContain('ZTF26')
  await expect(catalog).toContainText('Enter a new name or clear the filters')
  await button(page, 'Sky Map').click()
  await button(page, 'No matching events · Edit filters').click()
  await expect(query).toBeFocused()
  await query.fill('EP')
  await query.press('Enter')
  await expect(catalog.locator('[data-event]')).toHaveCount(1)
  await page.goBack()
  await expect(catalog.getByRole('status')).toContainText('0 of 1')
  await button(page, 'Clear filters').click()
  await expect(catalog.locator('[data-event]')).toHaveCount(1)
})

test('an unselected sky stays unselected after clearing the interval and reloading', async ({
  page,
}) => {
  await start(page)
  await button(page, 'Events').click()
  await page.getByLabel('Opened from · UTC').fill('2026-03-21T13:03')
  await button(page, 'Apply filters').click()
  await button(page, 'Clear filters').click()
  await button(page, 'Sky Map').click()
  await expect(page.locator('aside')).toBeHidden()
  const link = page.url()
  await page.reload()
  await expect(page.locator('#clock')).toHaveText('08:01 UTC')
  await expect(page.locator('aside')).toBeHidden()
  expect(page.url()).toBe(link)
})

test('a later search cannot bring a camera or ruler into an earlier event link', async ({ page }) => {
  await start(page)
  await button(page, 'Events').click()
  await page.getByRole('slider').press('+')
  const link = new URLSearchParams(new URL(page.url()).hash.slice(5))
  link.set('at', String(Date.parse('2026-03-22T07:59Z')))
  link.delete('candid')
  link.set('fov', '12')
  // Also cover older links without the explicit viewport clock.
  for (const extra of [{}, { q: 'ZTF26aaonmha' }, { sensor: 'ZTF' }, { status: 'proposed' }]) {
    const stale = new URLSearchParams(link)
    if (Object.keys(extra).length) stale.delete('viewportAt')
    for (const [key, value] of Object.entries(extra)) stale.set(key, value)
    await page.goto('/#sky?' + stale)
    await expect(page.locator('#clock')).toHaveText('07:59 UTC')
    await expect(page.locator('#catalog [data-event]')).toHaveCount(1)
    expect(page.url() + (await page.content())).not.toMatch(
      /ZTF26aaonmha|[&?](?:q|sensor|status|fov|span)=/,
    )
  }
})

test('exposure filters only offer visible candidates within the fixed knowledge snapshot', async ({
  page,
}) => {
  await start(page)
  await button(page, 'Observations').click()
  await expect(page.locator('#clock')).toHaveText('07:35:25.002222720 UTC')
  await jump(page, '2026-03-22T07:35:25.002')
  await expect(page.locator('#clock')).toHaveText('07:35:25.002 UTC')
  await expect(page.locator('img,.strip')).toHaveCount(0)
  await button(page, 'Next change').click()
  await expect(page.locator('#clock')).toHaveText('07:35:25.002222720 UTC')
  await expect(page.locator(hasImages ? 'aside .strip img' : 'aside .strip .missing')).toHaveCount(3)
  await button(page, 'Events').click()
  const catalog = page.locator('#catalog')
  await catalog.getByLabel('Name or alias').fill('ZTF26')
  await catalog.getByLabel('Instrument').selectOption('ZTF')
  await catalog.getByLabel('Status').selectOption('proposed')
  await button(page, 'Apply filters').click()
  const pinned = page.url()
  await page.getByRole('slider').press('Home')
  await expect(page.locator('#fixedCutoff')).toContainText('22 Mar 2026 · 08:01 UTC')
  await expect(catalog.getByLabel('Status').locator('option')).toHaveText(['All', 'No candidate'])
  expect(page.url() + (await page.content())).not.toMatch(/ZTF26|>ZTF<|proposed/i)
  await page.goBack()
  await expect(catalog.getByLabel('Instrument')).toHaveValue('ZTF')
  await expect(page.locator('#clock')).toHaveText('07:35:25.002222720 UTC')
  expect(page.url()).toBe(pinned)
  await button(page, 'Knowledge').click()
  await expect(page.locator('#clock')).toHaveText('08:01 UTC')
  await jump(page, '2026-03-22T23:10')
  await expect(catalog.getByLabel('Status').locator('option')).toHaveText(['All', 'Supported'])
  await expect(catalog.getByLabel('Status')).toHaveValue('')
  await expect(catalog.locator('[data-event]')).toContainText('Supported')
})

for (const [width, height] of [
  [1280, 800],
  [390, 844],
]) {
  test(`event filters follow the received clock and selection at ${width} × ${height}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height })
    await start(page)
    await button(page, 'Whole sky').click()
    await button(page, 'Events').click()
    const catalog = page.locator('#catalog')
    const row = catalog.locator('[data-event]')
    const name = catalog.getByLabel('Name or alias')
    const instrument = catalog.getByLabel('Instrument')
    const status = catalog.getByLabel('Status')
    const from = catalog.getByLabel('Opened from · UTC')
    const until = catalog.getByLabel('Through · UTC')
    const apply = button(page, 'Apply filters')
    await expect(instrument.locator('option')).toHaveText(['All', 'EP/FXT', 'EP/WXT', 'ZTF'])
    await expect(status.locator('option')).toHaveText(['All', 'Proposed'])
    await name.fill('ztf26')
    await instrument.selectOption('ZTF')
    await status.selectOption('proposed')
    await from.fill('2026-03-21T13:02')
    await until.fill('2026-03-21T13:01')
    await apply.click()
    expect(await until.evaluate((el: HTMLInputElement) => el.validity.customError)).toBe(true)
    await until.fill('2026-03-21T13:02')
    await apply.press('Enter')
    await expect(catalog.getByRole('status')).toHaveText('1 of 1 shown · 1 mapped · 0 unmapped')
    await expect(row).toContainText('EP260321a')
    const link = page.url()
    await page.reload()
    await expect(name).toHaveValue('ztf26')
    await expect(instrument).toHaveValue('ZTF')
    await expect(status).toHaveValue('proposed')
    await expect(from).toHaveValue('2026-03-21T13:02')
    await expect(until).toHaveValue('2026-03-21T13:02')
    expect(await catalog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
    for (const field of [name, instrument, status, from, until, apply, row])
      expect((await field.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    await row.press('Space')
    await expect(page.locator('.skyHit[aria-pressed=true]')).toBeFocused()
    await expect(page.locator('aside')).toContainText('EP260321a')
    await expect(page.locator('#clock')).toHaveText('08:01 UTC')
    const camera = new URLSearchParams(new URL(page.url()).hash.slice(5))
    expect(Number(camera.get('x'))).toBeCloseTo(420.1426, 3)
    expect(camera.get('sensor')).toBe('ZTF')
    await page.goBack()
    await expect(row).toBeFocused()
    expect(page.url()).toBe(link)
    await until.fill('2026-03-21T13:03')
    await from.fill('2026-03-21T13:03')
    await apply.click()
    await expect(row).toHaveCount(0)
    await expect(page.getByText('Synthetic delivery', { exact: true })).toBeInViewport({ ratio: 1 })
    await expect(page.locator('#atlasCount')).toHaveText('0 of 0 cases mapped')
    await expect(page.locator('.skyHit, #points [data-event]')).toHaveCount(0)
    if (width === 390) await button(page, 'Search').click()
    const quick = page.getByRole('combobox', { name: 'Find an event' })
    await quick.focus()
    await expect(page.locator('#results')).toContainText('No matching events')
    await quick.press('Escape')
    await page.goBack()
    await expect(row).toHaveCount(1)
    await expect(apply).toBeFocused()
    await page.getByRole('slider').press('+')
    await jump(page, '2026-03-22T07:59')
    await expect(status.locator('option')).toHaveText(['All', 'No candidate'])
    await expect(instrument.locator('option')).toHaveText(['All', 'EP/FXT', 'EP/WXT'])
    await expect(name).toHaveValue('')
    await expect(from).toHaveValue('')
    await expect(until).toHaveValue('')
    expect(page.url() + (await page.content())).not.toMatch(
      /ztf26|proposed|[?&](?:q|sensor|span|until|from)=/i,
    )
  })
}

test('filtered list and direct evidence still work without the map or a position', async ({ page }) => {
  await page.addInitScript(() => {
    HTMLCanvasElement.prototype.getContext = () => null
  })
  await page.route('/api/view**', async (route) => {
    const response = await route.fetch({ maxRedirects: 0 })
    const view: Snapshot = await response.json()
    if (view.events.length)
      view.events.push({
        ...view.events[0],
        name: 'Unlocated',
        instruments: ['VT'],
        directions: [],
        fieldLayers: [],
        position: null,
        detections: [],
        unmappedReason: 'No stationary J2000 point in the eligible reports',
      })
    await route.fulfill({ json: view })
  })
  await start(page)
  const disableMap = () => page.addStyleTag({ content: '#map { display:none !important }' })
  const hidden = await disableMap()
  await button(page, 'Events').click()
  await page.getByLabel('Instrument').selectOption('VT')
  await button(page, 'Apply filters').click()
  const catalog = page.locator('#catalog')
  await expect(catalog.getByRole('status')).toHaveText('1 of 2 shown · 0 mapped · 1 unmapped')
  await expect(catalog).toContainText('No stationary J2000 point')
  await catalog.locator('[data-event]').press('Enter')
  await expect(page.locator('aside')).toContainText('Unlocated')
  await expect(button(page, 'Save event')).toBeFocused()
  await button(page, 'Evidence').click()
  await expect(page.getByRole('dialog')).toContainText('Unlocated')
  await page.keyboard.press('Escape')
  await expect(button(page, 'Evidence')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(catalog.locator('[data-event]')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(catalog.locator('[data-event]')).toBeFocused()
  await page.setViewportSize({ width: 390, height: 844 })
  await hidden.evaluate((el) => el.parentNode?.removeChild(el))
  await expect(page.locator('#map')).toBeVisible()
  await catalog.locator('[data-event]').press('Enter')
  await page.keyboard.press('Escape')
  await expect(catalog.locator('[data-event]')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(page.locator('#map')).toBeFocused()
  await disableMap()
  await button(page, 'Events').click()
  await button(page, 'Clear filters').click()
  await expect(catalog.locator('[data-event]')).toHaveCount(2)
  await page.getByRole('slider').press('Home')
  await expect(page.locator('#clock')).toHaveText('08:00 UTC')
  await expect(page.locator('#points [data-event]')).toHaveCount(0)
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
    const url = '/api/view?at=' + Date.parse('2026-03-22T' + time + 'Z') + '&**'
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
  const target = '/api/view?at=' + Date.parse('2026-03-26T08:00Z') + '&**'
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
      await expect(page.locator('dialog')).toContainText('07:35:25.002222720 UTC')
      await page.keyboard.press('Escape')
      await page.locator('.summary').click()
    }
  }
})
