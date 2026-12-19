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

async function screenshot(page, name, width) {
  await page.evaluate(() => document.fonts.ready)
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  if (process.env.WORKSPACE_SCREENSHOTS === '1') {
    await page.screenshot({
      path: resolve('../../.gate-logs/ISSUE-0011/workspace-' + name + '-' + width + '.png'),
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

async function exercise(browser, width, height) {
  const dir = await mkdtemp(join(tmpdir(), 'replay-workspace-'))
  let server
  let context
  try {
    server = await start(dir)
    const { origin, port } = server
    const oldToken = width === 1280 ? await boundaries(server) : undefined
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
  await exercise(browser, 1280, 800)
  await exercise(browser, 390, 844)
} finally {
  await browser.close()
}
