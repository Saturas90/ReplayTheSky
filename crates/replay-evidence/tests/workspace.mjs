// Real browser, process restart and SQLite files. Never start the normal profile.
import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { appendFile, mkdtemp, rm, unlink, writeFile } from 'node:fs/promises'
import { createConnection } from 'node:net'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { workspace } from '../../../scripts/workspace.mjs'

const limit = 5 * 1024 * 1024
// Independently phrased from the FXT values in docs/acceptance.md (GCN 44075).
// This is an offline paraphrase and UI control, not a copy of the archive file.
const position =
  'FXT reports RA 149.9287 deg, Dec +0.4177 deg (J2000), radius about 10 arcsec at 90% confidence'
const sample = {
  circularId: 44075,
  createdOn: 1774153952742,
  subject: 'EP260321a · FXT follow-up (paraphrase)',
  format: 'text/plain',
  body: position + '.',
}
const button = (page, name) => page.getByRole('button', { name, exact: true })
async function importFile(page, data) {
  const chooser = page.waitForEvent('filechooser')
  await button(page, 'Import').click()
  await (
    await chooser
  ).setFiles({
    name: 'private-local-file.json',
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(data)),
  })
}

async function start(dir, port = '0') {
  const child = workspace(process.env.CARGO_TARGET_DIR ?? 'target', ['--test-store', dir, port])
  const lines = createInterface({ input: child.stdout })
  try {
    for await (const line of lines) {
      const match = /http:\/\/127\.0\.0\.1:(\d+)\/$/.exec(line)
      if (!match) continue
      return {
        origin: match[0].slice(0, -1),
        port: match[1],
        async stop() {
          if (child.exitCode !== null || child.signalCode !== null) return
          const exit = once(child, 'exit')
          child.kill()
          await exit
        },
      }
    }
    throw Error('Workspace did not start')
  } catch (error) {
    child.kill()
    throw error
  }
}

// Raw HTTP avoids client normalization of methods, framing, paths and headers.
async function boundaries({ origin, port }) {
  const get = await fetch(origin + '/api/events')
  const token = get.headers.get('x-import-token')
  assert.ok(token && /^[\da-f]{64}$/.test(token))
  const host = 'Host: 127.0.0.1:' + port
  const from = 'Origin: ' + origin
  const auth = 'X-Import-Token: ' + token
  const json = 'Content-Type: application/json'
  const size = 'Content-Length: 2'
  const valid = [host, from, auth, json, size]
  for (const [status, target, headers, method = 'POST'] of [
    [403, '/api/import', [host, auth, json, size]],
    [403, '/api/import', ['Host: localhost:' + port, from, auth, json, size]],
    [403, '/api/import', [...valid, host]],
    [403, '/api/import', [...valid, 'Origin: null']],
    [403, '/api/import', [host, 'Origin: http://127.0.0.1:4183', auth, json, size]],
    [403, '/api/import', [...valid, 'Sec-Fetch-Site: same-site']],
    [403, '/api/import', [host, from, json, size]],
    [403, '/api/import', [host, from, 'X-Import-Token: wrong', json, size]],
    [403, '/api/import', [...valid, auth]],
    [405, '/api/import', [host], 'GET'],
    [405, '/api/import', valid, 'PUT'],
    [404, '/api/import?path=../../secrets.json', valid],
    [400, '/api/import', [...valid, size]],
    [400, '/api/import', [...valid, 'Transfer-Encoding: chunked']],
    [400, '/api/import', [host, from, auth, json]],
    [415, '/api/import', [...valid, 'Content-Encoding: gzip']],
    [415, '/api/import', [host, from, auth, size, 'Content-Type: text/plain']],
    [413, '/api/import', [host, from, auth, json, 'Content-Length: ' + (limit + 1)]],
    [403, '/api/events', [host, 'Origin: null'], 'GET'],
    [403, '/api/events', [host, 'Sec-Fetch-Site: cross-site'], 'GET'],
    [404, '/.local/workspace/evidence.sqlite3', [host], 'GET'],
    [404, '/%2e%2e/Cargo.toml', [host], 'GET'],
  ]) {
    const socket = createConnection(Number(port), '127.0.0.1')
    socket.setTimeout(5000, () => socket.destroy(Error('Request timed out')))
    socket.write([method + ' ' + target + ' HTTP/1.1', ...headers, '', ''].join('\r\n'))
    let response = ''
    for await (const chunk of socket) response += chunk
    assert.equal(response.split(' ')[1], String(status), target)
    assert.ok(!response.includes(token))
    assert.ok(!/access-control-allow-origin/i.test(response))
    assert.ok(response.endsWith('\r\n\r\n'))
  }
  const rejected = await fetch(origin + '/api/import', {
    method: 'POST',
    headers: { Origin: origin, 'X-Import-Token': token, 'Content-Type': 'application/json' },
    // At the byte ceiling the entire body must reach the decoder, even when
    // it spans multiple reads. The file is syntactically valid but has a bad ID.
    body: '{"circularId":"../../private?token=hidden"}'.padStart(limit),
  })
  assert.equal(rejected.status, 422)
  assert.deepEqual(await rejected.json(), { error: 'InvalidCircularId' })
  assert.equal((await (await fetch(origin + '/api/events')).json()).revision, null)
  return token
}

async function screenshot(page, name, width, issue = '0011') {
  await page.evaluate(() => document.fonts.ready)
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  if (process.env.WORKSPACE_SCREENSHOTS === issue || process.env.WORKSPACE_SCREENSHOTS === '1') {
    await page.screenshot({
      path: resolve('../../.gate-logs/ISSUE-' + issue + '/workspace-' + name + '-' + width + '.png'),
    })
  }
}

function blobPath(dir, bytes) {
  return join(dir, 'blobs', createHash('sha256').update(bytes).digest('hex'))
}

async function oversizedRestart() {
  const dir = await mkdtemp(join(tmpdir(), 'replay-workspace-'))
  let server
  try {
    server = await start(dir)
    const { origin, port } = server
    const events = origin + '/api/events'
    const token = (await fetch(events)).headers.get('x-import-token')
    async function publish(body) {
      const response = await fetch(origin + '/api/import', {
        method: 'POST',
        headers: { Origin: origin, 'X-Import-Token': token, 'Content-Type': 'application/json' },
        body,
      })
      assert.equal(response.status, 201)
      return (await response.json()).revision
    }
    // Six full deliveries plus one smaller file fill the 32 MiB membership.
    // Increasing only the last blob must fail before reading its contents.
    const full = Buffer.alloc(limit, ' ')
    full.write(JSON.stringify(sample))
    const earlier = await publish(full)
    for (let i = 1; i < 6; i++) await publish(full)
    const last = full.subarray(0, 2 * 1024 * 1024)
    const latest = await publish(last)
    await server.stop()
    server = undefined
    await appendFile(blobPath(dir, last), ' ')
    server = await start(dir, port)
    for (const url of [events, events + '/' + latest]) {
      const response = await fetch(url)
      assert.equal(response.status, 404)
      assert.equal(await response.text(), '')
    }
    const saved = await (await fetch(events + '/' + earlier)).json()
    assert.equal(saved.revision, earlier)
    assert.equal(saved.cases.reports[0].number, '44075')
    console.log('Passed restart with a corrupted over-budget membership')
  } finally {
    await server?.stop()
    await rm(dir, { recursive: true, force: true })
  }
}

// Synthetic document numbers, versions and references in a separate store.
// The two positions paraphrase the GCN measurements from Case B in docs/acceptance.md.
async function compare(page, width) {
  const vt = {
    circularId: '9101',
    subject: 'SVOM/VT observation of GRB 261216B (synthetic)',
    format: 'text/plain',
    body: 'GRB 261216B: SVOM/VT RA 303.73743 deg, Dec +81.77884 deg (J2000).',
    eventId: 'Synthetic group A',
  }
  const fxt = {
    circularId: '9102',
    subject: 'FXT follow-up of EP261216a (synthetic)',
    format: 'text/plain',
    body: 'EP261216a: EP/FXT RA 303.7429 deg, Dec +81.7794 deg (J2000), radius 10 arcsec at 90% confidence.',
    version: '1',
  }
  const bridge = {
    circularId: '9103',
    subject: 'EP261216a and GRB 261216B are paired',
    format: 'text/plain',
    body: 'References for EP261216a and GRB 261216B: GCNs 9101, 9102.',
    eventId: 'Synthetic group B',
    version: '1',
  }
  const rows = page.getByRole('list')
  const row = (id, version) =>
    rows.getByRole('link', { name: new RegExp('GCN ' + id + '.*Version ' + version) })
  for (const version of ['2', '1']) {
    await importFile(page, { ...vt, version })
    await expect(row('9101', version)).toBeVisible()
  }
  await expect(row('9101', '2')).toContainText('Current')
  await expect(row('9101', '1')).toContainText('Earlier')
  await importFile(page, fxt)
  await expect(row('9102', '1')).toBeVisible()
  await expect(page.getByText('Instrument positions')).toHaveCount(0)
  await importFile(page, bridge)
  await expect(row('9103', '1')).toContainText('Synthetic group B')
  await expect(row('9101', '2')).toContainText('Synthetic group A')
  await expect(page.getByText('≈ 3.4630″')).toBeVisible()
  await expect(page.getByText('RA 303.73743° · Dec 81.77884°')).toBeVisible()
  await expect(page.getByText('RA 303.7429° · Dec 81.7794°')).toBeVisible()
  await expect(page.getByText('Radius 10″ · 90% confidence')).toBeVisible()
  await expect(page.getByText('SVOM/VT centre inside this radius')).toBeVisible()
  await expect(page.getByText('Footprint overlap unknown', { exact: true })).toBeVisible()
  await expect(page.getByText(/No physical confirmation/)).toBeVisible()
  const paired = page.url()
  await screenshot(page, 'comparison', width, '0016')

  const position = page.getByRole('link', { name: 'GCN 9101 · v2', exact: false })
  await position.click()
  await expect(page.getByText('Cone search · Deferred · The radius is unknown')).toBeVisible()
  const passage = page.getByRole('blockquote').filter({ hasText: vt.body.slice(0, -1) })
  await expect(passage).toBeVisible()
  assert.ok(page.url().startsWith(paired + '&report='))
  const current = page.url()
  const versions = page.getByRole('navigation', { name: 'Report versions' })
  await versions.getByText('Version 1 · Earlier').click()
  await expect(versions.getByText('Version 1 · Earlier')).toHaveAttribute('aria-current', 'page')
  await expect(passage).toBeVisible()
  await expect(page.getByText(/Cone search/i)).toHaveCount(0)
  assert.notEqual(page.url().split('&source=')[0], current.split('&source=')[0])
  await screenshot(page, 'versions', width, '0016')
  await versions.getByText('Version 2 · Current').click()
  await expect(versions.getByText('Version 2 · Current')).toHaveAttribute('aria-current', 'page')
  assert.equal(page.url(), current.split('&source=')[0])

  // An amendment removes the only direct pairing. The withdrawn evidence
  // still opens both old passages from this new revision.
  await importFile(page, { ...bridge, subject: 'EP261216a compared with GRB 261216B', version: '2' })
  await expect(row('9103', '2')).toContainText('Current')
  await expect(page.getByText('No current comparison.')).toBeVisible()
  const withdrawn = page.url()
  await page.getByText(/Comparison history.*1 withdrawn/).click()
  await expect(page.getByRole('heading', { name: 'Support withdrawn' })).toBeVisible()
  await expect(page.getByText('≈ 3.4630″')).toBeVisible()
  const discussion = page.getByRole('link', { name: /Shared discussion · GCN 9103 · v1/ })
  await discussion.click()
  await expect(page.getByRole('heading', { name: 'Earlier discussion' })).toBeVisible()
  await expect(page.getByRole('blockquote').filter({ hasText: bridge.body })).toBeVisible()
  await expect(
    page.getByText('body · UTF-8 bytes [0, ' + Buffer.byteLength(bridge.body) + ')'),
  ).toBeVisible()
  assert.ok(page.url().startsWith(withdrawn + '&report='))
  await page.goBack()
  await expect(discussion).toBeFocused()
  await page.getByRole('combobox', { name: 'Comparison change' }).selectOption({ index: 1 })
  await expect(page.getByRole('heading', { name: 'Centre inside' })).toBeVisible()
  const pastPosition = page.getByRole('link', { name: /GCN 9102 · v1/ })
  await pastPosition.click()
  await expect(page.getByText('Cone search · Pending · No request sent')).toBeVisible()
  await expect(page.getByRole('blockquote').filter({ hasText: fxt.body.slice(0, -1) })).toBeVisible()
  assert.ok(page.url().startsWith(withdrawn + '&report='))
  await page.goBack()
  await expect(pastPosition).toBeFocused()
  await expect(page.getByRole('heading', { name: 'Centre inside' })).toBeVisible()

  // Equal version with a second payload, then an unordered document and
  // obsolete trigger readings. None can silently win by arrival.
  await importFile(page, { ...fxt, body: 'Synthetic conflicting position.' })
  await expect(row('9102', '1')).toHaveCount(2)
  await expect(row('9102', '1')).toHaveText([/Conflict/, /Conflict/])
  await row('9102', '1').first().click()
  await expect(page.getByText('No single version is current for this Circular.')).toBeVisible()
  await expect(page.getByText(/Past cone search \(inactive\)/)).toBeVisible()
  const trigger = {
    circularId: '9104',
    format: 'text/plain',
    subject: 'Synthetic trigger',
    body: 'EP261216a: WXT trigger 01:23:45 UTC.',
  }
  await importFile(page, { ...trigger, version: '10' })
  await expect(row('9104', '10')).toBeVisible()
  await importFile(page, { ...trigger, version: '9', body: 'EP261216a: WXT trigger 02:23:45 UTC.' })
  await expect(row('9104', '9')).toContainText('Earlier')
  await expect(page.getByText('Conflicting trigger times in this revision')).toHaveCount(0)
  await importFile(page, trigger)
  await expect(row('9104', '10')).toContainText('Unordered')
  await expect(row('9104', 'unknown')).toContainText('Unordered')

  if (width === 390) {
    // Choose a late measurement with decimal precision beyond a JS number.
    // Then overflow the comparison budget without losing the source list.
    const point = 'EP260101a: VT RA 10 deg, Dec 0 deg (J2000). '
    const first = 'EP260101a: FXT RA 11 deg, Dec 0 deg (J2000). '
    const ra = '10.000000000000000000000001'
    const last = first.replace('11', ra)
    const many = { circularId: '9201', version: '1', format: 'text/plain', body: point }
    await importFile(page, many)
    await expect(row('9201', '1')).toBeVisible()
    await importFile(page, { ...many, circularId: '9202', body: first.repeat(64) + last })
    await page.getByRole('combobox', { name: 'Current comparison' }).selectOption({ index: 64 })
    await expect(page.getByText('RA ' + ra + '° · Dec 0°')).toBeVisible()
    const laterPoint = page.getByRole('link', { name: /GCN 9202 · v1/ })
    await laterPoint.click()
    await expect(page.getByRole('blockquote').filter({ hasText: ra })).toBeInViewport()
    await page.goBack()
    await expect(laterPoint).toBeFocused()
    await expect(page.getByText('RA ' + ra + '° · Dec 0°')).toBeVisible()
    await importFile(page, { ...many, version: '2', body: point.repeat(65) })
    await expect(page.getByText(/Comparison limit reached/)).toBeVisible()
    await expect(page.getByText(/Comparison history/)).toHaveCount(0)
    await expect(row('9201', '2')).toContainText('Current')
    const radius = '20.000000000000000001'
    const body = last.replace('(J2000)', '(J2000), radius ' + radius + ' arcsec')
    await importFile(page, { ...many, version: '0', body })
    await row('9201', '0').click()
    await expect(page.getByText('RA ≈ 10° · Dec ≈ 0° · Radius ≈ 20″')).toBeVisible()
    await expect(page.getByRole('blockquote').filter({ hasText: radius })).toContainText(ra)
  }
  await page.goto(paired)
  await expect(page.getByText('≈ 3.4630″')).toBeVisible()
  await expect(page.getByText(/withdrawn/)).toHaveCount(0)
}

async function exercise(browser, width, height, comparison = false) {
  const dir = await mkdtemp(join(tmpdir(), 'replay-workspace-'))
  let server
  let context
  try {
    server = await start(dir)
    const { origin, port } = server
    const oldToken = width === 1280 && !comparison ? await boundaries(server) : undefined
    context = await browser.newContext({
      viewport: { width, height },
      hasTouch: width === 390,
      isMobile: width === 390,
      serviceWorkers: 'block',
      timezoneId: 'America/New_York',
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
    page.on('pageerror', () => errors.push('Page error'))
    await page.goto(origin)
    if (comparison) {
      await compare(page, width)
      assert.deepEqual(errors, [])
      console.log('Passed received versions and position evidence at ' + width + '×' + height)
      return
    }
    await expect(page.getByRole('heading', { name: 'No events yet' })).toBeVisible()
    await screenshot(page, 'empty', width)
    await importFile(page, { circularId: 'invalid?token=hidden' })
    await expect(page.getByRole('alert')).toContainText('circularId')
    await expect(page.locator('body')).not.toContainText('hidden')
    await importFile(page, sample)
    const entry = page.getByRole('link', { name: /44075.*EP260321a/ })
    await expect(entry).toBeVisible()
    await entry.click()
    const quote = page.getByRole('blockquote').filter({ hasText: position })
    await expect(quote).toHaveText(position)
    await expect(
      page.getByText('body · UTF-8 bytes [0, ' + Buffer.byteLength(position) + ')'),
    ).toBeVisible()
    await expect(page.getByRole('link', { name: /GCN Circular 44075/ })).toHaveAttribute(
      'href',
      'https://gcn.nasa.gov/circulars/44075',
    )
    await expect(page.locator('body')).toContainText('2026-03-22 04:32:32.742 UTC')
    await expect(page.locator('body')).not.toContainText('private-local-file')
    const pinned = page.url()
    await screenshot(page, 'evidence', width)
    await page.goBack()
    await expect(entry).toBeFocused()
    if (width === 390) {
      // Remove the sole published source. A fresh page must still allow the
      // user to restore the original bytes with a new authenticated import.
      await server.stop()
      server = undefined
      await unlink(blobPath(dir, JSON.stringify(sample)))
      server = await start(dir, port)
      const forbidden = await fetch(origin + '/api/events', { headers: { Origin: 'null' } })
      assert.equal(forbidden.status, 403)
      assert.equal(forbidden.headers.has('x-import-token'), false)
      await page.goto(origin)
      await expect(page.getByRole('alert')).toContainText('Revision unavailable')
      await expect(entry).toHaveCount(0)
      await expect(button(page, 'Import')).toBeEnabled()
      await importFile(page, sample)
      await expect(entry).toBeVisible()
      await page.goto(pinned)
      await expect(quote).toHaveText(position)
    }
    const markup = '<img src="https://invalid.example/" onerror="alert(1)">'
    const key = '009007199254740993'
    const later = { circularId: key, subject: markup, format: 'text/html' }
    await importFile(page, later)
    await page.getByRole('link', { name: new RegExp(key) }).click()
    await expect(page.getByRole('heading', { name: markup })).toBeVisible()
    await expect(page.locator('body')).toContainText('text extraction skipped')
    await expect(page.locator('img')).toHaveCount(0)
    const newer = page.url()
    if (width === 1280) {
      // Synthetic conflict at the same clock reading with different date precision.
      await importFile(page, {
        circularId: '00031',
        subject: 'GRB 261216B',
        format: 'text/plain',
        body: 'WXT trigger 01:23:45 UTC on March 21. WXT trigger 01:23:45 UTC on 2026-03-22. WXT trigger 01:23:45 UTC.',
      })
      await page.getByRole('link', { name: /00031.*GRB 261216B/ }).click()
      await expect(page.getByText('Conflicting trigger times in this revision')).toBeVisible()
      for (const summary of [
        '2026-03-22 01:23:45 UTC',
        'Mar 21 (year unknown) 01:23:45 UTC',
        '01:23:45 UTC',
      ]) {
        await expect(page.getByText(summary, { exact: true })).toBeVisible()
      }
    }
    await server.stop()
    server = undefined
    server = await start(dir, port)
    if (oldToken) {
      const stale = await fetch(origin + '/api/import', {
        method: 'POST',
        headers: { Origin: origin, 'X-Import-Token': oldToken, 'Content-Type': 'application/json' },
        body: JSON.stringify(sample),
      })
      assert.equal(stale.status, 403)
    }
    await page.goto(origin)
    await expect(page.getByRole('link', { name: new RegExp(key) })).toBeVisible()
    await page.goto(pinned)
    await expect(quote).toHaveText(position)
    await expect(page.locator('body')).not.toContainText(key)
    if (width === 1280) {
      // Hold a read open while the user returns to the intact revision.
      // Discarding an eventual response without cancelling the request fails.
      const handle = 'f'.repeat(32)
      const stalled = origin + '/api/events/' + handle
      await page.route(stalled, () => {}, { times: 1 })
      const started = page.waitForRequest(stalled, { timeout: 5000 })
      await page.goto(origin + '/#revision=' + handle)
      const pending = await started
      const cancelled = page.waitForEvent('requestfailed', {
        predicate: (request) => request === pending,
        timeout: 5000,
      })
      await page.goto(pinned)
      await cancelled
      await expect(quote).toHaveText(position)
    }
    await page.goto(origin + '/#revision=' + '0'.repeat(32))
    await expect(page.getByRole('alert')).toContainText('Revision unavailable')
    await expect(page.locator('body')).not.toContainText('44075')
    await server.stop()
    server = undefined
    // Damage only the later source. Its revision and the head must fail closed
    // without preventing a restart or access to the first intact publication.
    const blob = blobPath(dir, JSON.stringify(later))
    if (width === 1280) await unlink(blob)
    else await writeFile(blob, JSON.stringify(sample))
    server = await start(dir, port)
    for (const url of [origin, newer]) {
      await page.goto(url)
      await expect(page.getByRole('alert')).toContainText('Revision unavailable')
      await expect(button(page, 'Import')).toBeEnabled()
      await expect(page.locator('body')).not.toContainText(key)
      await expect(quote).toHaveCount(0)
    }
    await page.goto(pinned)
    await expect(quote).toHaveText(position)
    await expect(page.locator('body')).not.toContainText(key)
    assert.deepEqual(errors, [])
    console.log('Passed workspace import, restart and pinned evidence at ' + width + '×' + height)
  } finally {
    await context?.close()
    await server?.stop()
    await rm(dir, { recursive: true, force: true })
  }
}

await oversizedRestart()
const browser = await chromium.launch()
try {
  await exercise(browser, 1280, 800, true)
  await exercise(browser, 390, 844, true)
  await exercise(browser, 1280, 800)
  await exercise(browser, 390, 844)
} finally {
  await browser.close()
}
