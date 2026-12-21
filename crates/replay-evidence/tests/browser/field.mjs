import assert from 'node:assert/strict'
import { expect } from '@playwright/test'

const arcsecond = Math.PI / (180 * 3600)
const near = (actual, expected, tolerance = 0.5) =>
  assert.ok(Math.abs(actual - expected) < tolerance, `${actual} vs ${expected}`)

export async function field(ui, origin, controls) {
  const { page, mobile, activate, button, at, close, details } = ui
  const plot = page.locator('#points')
  const ring = plot.locator('circle.errorRing')
  const scale = page.locator('#fieldScaleBar')
  const scaleLabel = page.locator('#fieldScaleLabel')
  const map = page.locator('#map')
  const credit = page.locator('#credit')
  const options = page.locator('#fieldControls')
  const dot = plot.locator('.fieldCandidateDot')
  const legend = page.locator('#legend')
  const openField = async () => {
    if (mobile) await activate(details.locator('.summary'))
    await activate(button('Zoom to field'))
    await expect(ring).toBeVisible()
  }
  const compare = async () => activate(options.locator('summary'))
  const toggleLayer = async (name, checked) => {
    await activate(button('Layers'))
    await page.locator('#layers').getByRole('checkbox', { name, exact: true }).setChecked(checked)
    await page.keyboard.press('Escape')
  }
  const centre = (target) =>
    target.evaluate((node) => {
      const box = node.getBBox()
      const p = new DOMPoint(box.x + box.width / 2, box.y + box.height / 2).matrixTransform(
        node.getScreenCTM(),
      )
      return [p.x, p.y]
    })
  const width = (target) =>
    target.evaluate((node) => node.getBBox().width * Math.abs(node.getScreenCTM().a))
  const separated = async (a, b) => {
    const [u, v] = await Promise.all([a.boundingBox(), b.boundingBox()])
    assert.ok(
      u.x + u.width <= v.x || v.x + v.width <= u.x || u.y + u.height <= v.y || v.y + v.height <= u.y,
      `Overlapping bounds: ${JSON.stringify(u)} and ${JSON.stringify(v)}`,
    )
  }
  const inMap = async (target) => {
    const [u, v] = await Promise.all([target.boundingBox(), map.boundingBox()])
    assert.ok(
      u.x >= v.x && u.x + u.width <= v.x + v.width && u.y >= v.y && u.y + u.height <= v.y + v.height,
    )
  }
  const measure = async (target, east, north) => {
    const [x, y] = await centre(ring)
    const [u, v] = await centre(target)
    const pixels = (await width(ring)) / (2 * Math.tan(10 * arcsecond))
    for (const [actual, expected] of [
      [x - u, east],
      [y - v, north],
    ]) {
      near(actual, pixels * Math.tan(expected * arcsecond))
      near(Math.atan(actual / pixels) / arcsecond, expected, 0.01)
    }
  }
  await page.goto(origin)
  await at('04:34')
  await activate(button('Next change'))
  await at('04:35')
  await openField()
  await expect(page.locator('#credit')).toContainText('Refinement')
  await expect(legend).toHaveText('Field centre')
  if (mobile) {
    await activate(details.locator('.summary'))
    await compare()
    await options.getByLabel('Angular units').selectOption('degrees')
    await inMap(scaleLabel)
    await separated(scaleLabel, page.locator('.tower'))
    await separated(button('Whole sky'), page.locator('.tower'))
    await options.getByLabel('Angular units').selectOption('arcseconds')
    const wxt = options.getByRole('checkbox', { name: /WXT .*44068/ })
    const fxt = options.getByRole('checkbox', { name: /FXT .*44068/ })
    await activate(wxt)
    await expect(wxt).toBeChecked()
    await activate(fxt)
    await expect(fxt).toBeChecked()
    await activate(button('Fit visible layers'))
    await expect(options.getByLabel('Angular units')).toBeHidden()
    await activate(details.locator('.summary'))
    await compare()
    await options.getByRole('checkbox', { name: /WXT .*44068/ }).uncheck()
    await options.getByRole('checkbox', { name: /FXT .*44068/ }).uncheck()
    await compare()
    await activate(button('Recenter'))
  } else {
    await page.mouse.move(500, 350)
    await page.mouse.down()
    await page.locator('#track').press('ArrowLeft')
    await at('04:34')
    const initialField = await plot.innerHTML()
    await page.mouse.move(506, 350)
    await page.mouse.up()
    await page.evaluate(
      () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))),
    )
    assert.equal(await plot.innerHTML(), initialField)
    await activate(button('Next change'))
    await at('04:35')
    await expect(page.locator('#credit')).toContainText('Refinement')
  }
  await activate(button('Next change'))
  await at('08:00')
  await expect(dot).toHaveCount(1)
  await expect(legend).toContainText('Optical candidate')
  const defaultCandidate = await centre(dot)
  await measure(dot, 0.01476, 2.68236)
  const before = [await width(ring), await scale.boundingBox(), await scaleLabel.innerText()]
  await activate(button('Zoom in'))
  await expect.poll(() => width(ring)).toBeGreaterThan(before[0])
  near(await width(ring), 2 * before[0])
  near((await scale.boundingBox()).width, 2 * before[1].width)
  await expect(scaleLabel).toHaveText(before[2])
  await measure(dot, 0.01476, 2.68236)
  await activate(button('Zoom out'))
  await expect.poll(async () => Math.abs((await width(ring)) - before[0])).toBeLessThan(0.5)

  const anchor = await centre(ring)
  await compare()
  await options.getByRole('checkbox', { name: /FXT .*44068.*20″/ }).check()
  await options.getByRole('checkbox', { name: /WXT .*44068.*180″/ }).check()
  await expect(plot.locator('.fieldLayer')).toHaveCount(2)
  await expect(legend).toContainText('Compared position')
  await separated(legend, credit)
  assert.deepEqual(await centre(ring), anchor)
  const early = plot.getByRole('img', { name: /FXT .*44068/ })
  const offAxis = early.locator('path')
  await expect(offAxis).toBeVisible()
  await activate(button('Zoom out'))
  await expect.poll(() => width(ring)).toBeLessThan(before[0] * 0.6)
  await testCircle(offAxis, ring)
  // Units change the labels while retaining the geometry.
  const geometry = await offAxis.getAttribute('d')
  for (const [unit, suffix] of [
    ['degrees', '°'],
    ['arcminutes', '′'],
    ['arcseconds', '″'],
  ]) {
    await options.getByLabel('Angular units').selectOption(unit)
    await expect(scaleLabel).toContainText(suffix)
    await expect(offAxis).toHaveAttribute('d', geometry)
  }
  await activate(button('Fit visible layers'))
  await expect.poll(() => width(ring)).toBeLessThan(before[0] / 5)
  await compare()
  await options.getByLabel('Angular units').selectOption('degrees')
  await expect(scaleLabel).toContainText('°')
  await inMap(scaleLabel)
  await separated(scaleLabel, page.locator('.tower'))
  await options.getByLabel('Angular units').selectOption('arcseconds')
  await compare()
  const wide = plot.getByRole('img', { name: /WXT .*44068/ })
  near((await width(wide.locator('path'))) / (await width(offAxis)), 9, 0.12)
  const centres = [
    await centre(ring),
    await centre(early.locator('rect')),
    await centre(wide.locator('rect')),
  ]
  assert.ok(Math.hypot(centres[0][0] - centres[1][0], centres[0][1] - centres[1][1]) > 1)
  assert.ok(Math.hypot(centres[0][0] - centres[2][0], centres[0][1] - centres[2][1]) > 10)
  await expect(details).toContainText('2.68″')
  await toggleLayer('X-ray', false)
  await expect(legend).toHaveText('Optical candidate')
  await expect(plot.locator('.fieldLayer')).toHaveCount(0)
  await compare()
  await expect(options.getByRole('checkbox', { name: /WXT .*44068/ })).toBeChecked()
  await activate(button('Fit visible layers'))
  await expect
    .poll(async () =>
      Math.hypot(...(await centre(dot)).map((value, axis) => value - defaultCandidate[axis])),
    )
    .toBeLessThan(0.5)
  await toggleLayer('Optical', false)
  await expect(dot).toHaveCount(0)
  await expect(legend).toBeEmpty()
  await toggleLayer('Optical', true)
  await toggleLayer('X-ray', true)
  await expect(legend).toContainText('Compared position')
  await page.locator('#track').press('ArrowLeft')
  await at('07:59')
  await expect(dot).toHaveCount(0)
  await expect(plot.locator('.fieldLayer')).toHaveCount(0)
  assert.doesNotMatch(await page.content(), /ZTF26aaonmha|3367316265315015017/)
  near(await width(ring), before[0])
  const rewound = await plot.innerHTML()
  await page.route(origin + '/api/view', (route) =>
    route.continue({
      url: origin + '/api/view?at=' + Date.parse('2026-03-22T07:59:00Z'),
    }),
  )
  await page.goto(origin)
  await at('07:59')
  await openField()
  assert.equal(await plot.innerHTML(), rewound)
  await page.unroute(origin + '/api/view')

  await page.route(origin + '/api/view', (route) =>
    route.fulfill({ contentType: 'application/json', body: controls.field }),
  )
  await page.goto(origin)
  await at('08:00')
  await activate(button('Whole sky'))
  const atlas = page.locator('#atlas')
  await expect(atlas).toContainText('2 of 2 cases mapped')
  await atlas.getByRole('checkbox', { name: 'VT' }).check()
  await activate(atlas.getByRole('button', { name: 'Case B control · VT' }))
  await openField()
  await compare()
  await options.getByRole('checkbox', { name: /FXT .*81002/ }).check()
  const fxt = plot.getByRole('img', { name: /FXT .*81002/ }).locator('rect')
  await expect(fxt).toBeVisible()
  await measure(fxt, 2.816, 2.016)
  await page.keyboard.press('Escape')
  const summary = options.locator('summary')
  await expect(summary).toBeFocused()
  await summary.press('Space')
  await expect(options.getByLabel('Angular units')).toBeVisible()
  await page.keyboard.press('Escape')
  await activate(button('Whole sky'))
  await expect(atlas).toContainText('2 of 2 cases mapped')
  await activate(atlas.getByRole('button', { name: 'Pole control · VT' }))
  await openField()
  await expect(page.locator('#credit')).toContainText('RA 0° meridian')
  await page.unroute(origin + '/api/view')
  await rewindSelection(ui, origin, controls)
  await close()
  console.log('Passed MAP2 local field controls, comparison and rewind', mobile ? 'phone' : 'desktop')
}

async function rewindSelection(ui, origin, controls) {
  const { page, mobile, activate, button, at, details } = ui
  const atlas = page.locator('#atlas')
  const plot = page.locator('#points')
  const map = page.locator('#map')
  const slider = page.getByRole('slider')
  const track = '/api/view'
  let body = controls.overview
  await page.route(
    (url) => url.origin === origin && url.pathname === track,
    (route) => route.fulfill({ contentType: 'application/json', body }),
  )
  for (const [prefix, hasPosition] of [
    [controls.time1[4][0], true],
    [controls.time1[0][0], false],
  ]) {
    body = controls.overview
    await page.goto(origin)
    await at('08:00')
    await activate(button('Whole sky'))
    await atlas.getByRole('checkbox', { name: 'VT' }).check()
    await activate(atlas.getByRole('button', { name: 'North · VT' }))
    if (mobile) await activate(details.locator('.summary'))
    await activate(button('Zoom to field'))
    await expect(plot.locator('circle.errorRing')).toBeVisible()
    await map.press('ArrowRight')
    await expect(plot.locator('path.errorRing')).toBeVisible()
    body = prefix
    const value = String(JSON.parse(body).at)
    await activate(page.locator('#dateBtn'))
    await page.locator('#utc').fill(new Date(Number(value)).toISOString().slice(0, 23))
    await activate(button('Go to time'))
    await expect(slider).toHaveAttribute('aria-valuenow', value)
    await expect(map).not.toHaveClass(/local/)
    if (hasPosition) {
      await expect(details).toContainText('EP260321a')
      await expect(plot.locator('.marker.active')).toHaveAttribute('data-event', 'EP260321a')
    } else {
      await expect(plot.locator('.marker')).toHaveCount(0)
    }
    const render = async () => {
      await page.evaluate(() => document.fonts.ready)
      return [
        await plot.innerHTML(),
        await page.locator('#sky').evaluate((canvas) => canvas.toDataURL()),
      ]
    }
    const hot = await render()
    // Force the opening grid to paint once with a fallback font.
    let release
    const ready = new Promise((resolve) => {
      release = resolve
    })
    await page.route(
      /woff2$/,
      async (route) => {
        await ready
        await route.continue()
      },
      { times: 1 },
    )
    await page.goto(origin, { waitUntil: 'domcontentloaded' })
    try {
      await expect(slider).toHaveAttribute('aria-valuenow', value)
    } finally {
      release()
    }
    assert.deepEqual(await render(), hot)
  }
}

async function testCircle(path, centre) {
  // Compare rendered segments against independent spherical points on the earlier FXT circle.
  const [x0, y0, radius] = await centre.evaluate((node) => {
    const matrix = node.getScreenCTM()
    const p = new DOMPoint(node.cx.baseVal.value, node.cy.baseVal.value).matrixTransform(matrix)
    return [p.x, p.y, node.r.baseVal.value * Math.abs(matrix.a)]
  })
  const projected = await path.evaluate((element) => {
    const length = element.getTotalLength()
    const count = Math.ceil(length * 5)
    const transform = element.getScreenCTM()
    return Array.from({ length: count + 1 }, (_, i) => {
      const p = element.getPointAtLength((i * length) / count)
      const screen = p.matrixTransform(transform)
      return [screen.x, screen.y]
    })
  })
  const rad = Math.PI / 180
  const scale = radius / Math.tan(10 * arcsecond)
  const a = 149.926 * rad
  const b = 0.4181 * rad
  const r = 20 * arcsecond
  for (let i = 0; i < 360; i++) {
    const bearing = i * rad
    const dec = Math.asin(Math.sin(b) * Math.cos(r) + Math.cos(b) * Math.sin(r) * Math.cos(bearing))
    const ra =
      a +
      Math.atan2(
        Math.sin(bearing) * Math.sin(r) * Math.cos(b),
        Math.cos(r) - Math.sin(b) * Math.sin(dec),
      )
    const da = ra - 149.9287 * rad
    const centreDec = 0.4177 * rad
    const depth =
      Math.sin(centreDec) * Math.sin(dec) + Math.cos(centreDec) * Math.cos(dec) * Math.cos(da)
    const x = x0 - (scale * Math.cos(dec) * Math.sin(da)) / depth
    const y =
      y0 -
      (scale *
        (Math.cos(centreDec) * Math.sin(dec) - Math.sin(centreDec) * Math.cos(dec) * Math.cos(da))) /
        depth
    const error = projected.reduce(
      (best, [px, py]) => Math.min(best, Math.hypot(x - px, y - py)),
      Infinity,
    )
    near(error, 0)
  }
}
