// Real browser, process restart and SQLite files. Never start the normal profile.
import { chromium, expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { appendFile, mkdtemp, readdir, rm, unlink, writeFile } from 'node:fs/promises'
import { createConnection } from 'node:net'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { DatabaseSync } from 'node:sqlite'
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

async function start(dir, port = '0', scripted = false) {
  const child = workspace(process.env.CARGO_TARGET_DIR ?? 'target', [
    scripted === 'gcn' ? '--test-gcn' : scripted ? '--test-fink' : '--test-store',
    dir,
    port,
  ])
  const lines = createInterface({ input: child.stdout })
  const deadline = setTimeout(() => child.kill(), 20000)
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
  } finally {
    clearTimeout(deadline)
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
    [403, '/api/events/acknowledge', [host, auth, json, size]],
    [403, '/api/events/acknowledge', [host, from, json, size]],
    [403, '/api/events/acknowledge', [...valid, 'Sec-Fetch-Site: same-site']],
    [405, '/api/events/acknowledge', [host], 'GET'],
    [413, '/api/events/acknowledge', [host, from, auth, json, 'Content-Length: 129']],
    [400, '/api/events?status=unknown', [host], 'GET'],
    [400, '/api/events?name=A&name=B', [host], 'GET'],
    [400, '/api/events?at=2026-03-22T08:01:00Z', [host], 'GET'],
    [403, '/api/gcn', [host, auth, json, size]],
    [403, '/api/gcn', [host, from, json, size]],
    [403, '/api/gcn', [...valid, 'Sec-Fetch-Site: same-site']],
    [403, '/api/gcn', [...valid, auth]],
    [405, '/api/gcn', [host], 'GET'],
    [404, '/api/gcn?url=https://invalid.example/', valid],
    [413, '/api/gcn', [host, from, auth, json, 'Content-Length: 2049']],
    [403, '/api/gcn/progress', [host, 'Origin: null'], 'GET'],
    [405, '/api/gcn/progress', valid],
    [403, '/api/fink', [host, auth, json, size]],
    [403, '/api/fink', [host, from, json, size]],
    [403, '/api/fink', [...valid, 'Sec-Fetch-Site: same-site']],
    [403, '/api/fink', [...valid, host]],
    [405, '/api/fink', [host], 'GET'],
    [404, '/api/fink?url=https://invalid.example/', valid],
    [404, '/api/fink/../../secrets', [host], 'GET'],
    [413, '/api/fink', [host, from, auth, json, 'Content-Length: 1025']],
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
    const early = await fetch(events + '/' + latest + '?at=' + encodeURIComponent(saved.cases.cutoff), {
      signal: AbortSignal.timeout(5000),
    })
    assert.deepEqual(await early.json(), { ...saved, revision: latest })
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
  const joined = page.getByRole('link', { name: /EP261216a · GRB261216B/ })
  await expect(joined).toBeVisible()
  await screenshot(page, 'comparison', width, '0016')
  await joined.click()
  await expect(page.getByRole('heading', { name: 'Merged' })).toBeVisible()
  const grouped = page.url()
  const centre = page.getByRole('combobox', { name: 'Centre on position' })
  await expect(centre.getByRole('option')).toHaveCount(2)
  await centre.selectOption('1')
  await expect(page.locator('.event-sky')).toContainText('303.73743°')
  assert.equal(page.url(), grouped + '&point=1')
  await page.reload()
  await expect(centre).toHaveValue('1')
  await page.goBack()
  await expect(centre).toBeFocused()
  await expect(page.locator('.event-sky')).toContainText('303.7429°')
  const id = new URLSearchParams(new URL(grouped).hash.slice(1)).get('event')
  assert.match(id, /^[0-9a-f]{64}$/)
  const checkLatest = page.getByRole('link', { name: /Check this ID/ })
  const loaded = page.waitForResponse((response) => response.url().endsWith('/api/events'))
  await checkLatest.click()
  await loaded
  await expect(checkLatest).toBeVisible()
  assert.equal(page.url(), grouped)
  await page.goBack()
  await expect(checkLatest).toBeFocused()
  await page.goBack()
  await expect(joined).toBeFocused()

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

  await page.goto(grouped)
  await expect(page.getByText(/^Active event ·/)).toBeVisible()
  await expect(page.getByText('Successors')).toHaveCount(0)
  await page.getByRole('link', { name: /Check this ID/ }).click()
  await expect(page.getByText(/^Historical event ·/)).toBeVisible()
  assert.equal(page.url(), withdrawn + '&event=' + id)
  await expect(page.getByRole('heading', { name: 'Split' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Positions at opening' })).toBeVisible()
  await expect(page.getByText('≈ 3.4630″')).toBeVisible()
  const successor = page.getByRole('link', { name: /EP261216a Active/ })
  await successor.click()
  await expect(page.getByRole('heading', { name: 'EP261216a', exact: true })).toBeVisible()
  const split = page.url()
  await expect(joined).toHaveAttribute('href', new URL(withdrawn).hash + '&event=' + id)
  await page.goBack()
  await expect(successor).toBeFocused()
  await screenshot(page, 'split', width, '0017')
  await page.goto(paired + '&event=' + split.split('&event=')[1])
  await expect(page.getByRole('alert')).toHaveText('Event unavailable in this view.')
  assert.equal(page.url(), paired)
  await expect(page.getByText(/Split|Successors/)).toHaveCount(0)
  // The VT comparison within EP predates the merge. Only its second
  // edition was in force when the two discussions joined again.
  async function localPosition(version) {
    await importFile(page, {
      ...vt,
      circularId: '9105',
      subject: 'EP261216a',
      body: 'EP261216a: SVOM/VT RA 303.74' + version + ' deg, Dec +81.77884 deg (J2000).',
      version,
    })
    await expect(row('9105', version)).toContainText('Current')
  }
  await localPosition('1')
  await localPosition('2')
  await importFile(page, { ...bridge, version: '3' })
  await expect(row('9103', '3')).toContainText('Current')
  await joined.click()
  await expect(page.getByText(/Earlier grouping restored/)).toBeVisible()
  assert.notEqual(page.url().split('&event=')[1], id)
  await expect(page.getByRole('link', { name: /EP261216a Historical/ })).toHaveAttribute(
    'href',
    new RegExp(split.split('&event=')[1] + '$'),
  )
  const restored = page.url()
  await localPosition('3')
  await importFile(page, {
    ...bridge,
    version: '4',
    subject: bridge.subject.replace('paired', 'separate'),
  })
  await expect(row('9103', '4')).toContainText('Current')
  await page.goto(restored)
  await page.getByRole('link', { name: /Check this ID/ }).click()
  await expect(page.getByRole('heading', { name: 'Positions at opening' })).toBeVisible()
  const atOpening = page.getByRole('combobox', { name: 'Event positions' })
  await expect(atOpening.getByRole('option')).toHaveCount(2)
  await atOpening.selectOption(await atOpening.getByRole('option', { name: /9105/ }).textContent())
  await expect(page.getByRole('link', { name: /GCN 9105 · v2/ })).toBeVisible()
  await expect(page.getByText(/RA 303.742°/)).toBeVisible()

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

  await alternatives(page, width)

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

async function alternatives(page, width) {
  const episode = { subject: 'EP260321a', format: 'text/plain', version: '1' }
  const claim = {
    ...episode,
    circularId: '9301',
    body: 'ZTFtwo is a candidate. ZTFother is a candidate. ZTFone is a candidate. ZTFthird is a candidate.',
  }
  const withdrawal = 'We withdraw the candidacy of ZTFtwo in GCN 9301 version 1.'
  const names = ['EP260321a and GRB 260321B', 'GRB 260321B and EP260322c']
  for (const source of [
    claim,
    { ...episode, circularId: '9302', body: 'ZTFthird is not a candidate.' },
    { ...episode, circularId: '9303', body: withdrawal },
    ...names.map((name, i) => ({
      ...episode,
      circularId: String(9304 + i),
      subject: name + ' are paired',
      body: 'References for ' + name + ': GCNs 9301, 9302.',
    })),
  ]) {
    await importFile(page, source)
    await expect(page.getByRole('status')).toContainText(source.circularId)
  }
  await expect(page.getByRole('heading', { name: 'Competing discussions' })).toBeVisible()
  for (const pair of ['EP260321a + GRB260321B', 'GRB260321B + EP260322c'])
    await expect(page.getByText(pair, { exact: true })).toBeVisible()
  await page.getByRole('link', { name: /EP260321a 4 assessments/ }).click()
  await expect(page.getByRole('heading', { name: 'EP260321a', exact: true })).toBeVisible()
  await expect(page.getByRole('link', { name: /^ZTF/ })).toHaveText([
    /ZTFoneSupported/,
    /ZTFotherSupported/,
    /ZTFthirdDisputed/,
    /ZTFtwoWithdrawn/,
  ])
  const disputed = page.getByRole('link', { name: /ZTFthird Disputed/ })
  await disputed.press('Space')
  const panel = page.getByRole('region', { name: 'Decision evidence' })
  await expect(panel).toBeFocused()
  await expect(panel).not.toHaveCSS('outline-style', 'none')
  const close = await panel.getByRole('link', { name: 'Close' }).boundingBox()
  assert.ok(close.width >= 44 && close.height >= 44)
  if (width === 390)
    assert.ok(
      await panel.getByRole('link', { name: 'Close' }).evaluate((link) => {
        const box = link.getBoundingClientRect()
        return document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2) === link
      }),
    )
  await expect(panel).toContainText('Reported support')
  await expect(panel).toContainText('Reported opposition')
  const decision = page.url()
  await page.reload()
  await expect(panel).toContainText('Explicit denial')
  await screenshot(page, 'decision', width, '0017')
  for (const [number, phrase] of [
    ['9301', 'ZTFthird is a candidate'],
    ['9302', 'ZTFthird is not a candidate'],
  ]) {
    const ref = panel.getByRole('link', { name: new RegExp(number) })
    await ref.click()
    await expect(page.locator('#passage')).toBeFocused()
    await expect(page.locator('#passage blockquote')).toContainText(phrase)
    await page.goBack()
    await expect(ref).toBeFocused()
    assert.equal(page.url(), decision)
  }
  await page.getByRole('link', { name: /ZTFtwo Withdrawn/ }).press('Enter')
  await expect(panel).toContainText('Removed support')
  await expect(panel).toBeFocused()
  await expect(panel).not.toHaveCSS('outline-style', 'none')
  await panel.getByRole('link', { name: /9303/ }).click()
  await expect(page.locator('#passage blockquote')).toHaveText(withdrawal)
  await page.goBack()
  await expect(panel).toContainText('Removed support')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('link', { name: /ZTFtwo Withdrawn/ })).toBeFocused()

  await importFile(page, { ...claim, body: 'ZTFone is not a candidate.' })
  await page.getByRole('link', { name: /EP260321a 4 assessments/ }).click()
  await page.getByRole('link', { name: /ZTFone Disputed/ }).click()
  await expect(panel).toContainText('Competing editions')
  const variants = panel.getByRole('link', { name: /GCN 9301 · v1/ })
  await expect(variants).toHaveCount(2)
  assert.notEqual(
    await variants.first().getAttribute('href'),
    await variants.last().getAttribute('href'),
  )
  const claims = []
  for (const variant of [variants.first(), variants.last()]) {
    await variant.click()
    await expect(page.locator('#passage')).toBeFocused()
    claims.push(await page.locator('#passage blockquote').textContent())
    await page.goBack()
    await expect(variant).toBeFocused()
  }
  assert.deepEqual(claims.sort(), ['ZTFone is a candidate', 'ZTFone is not a candidate'])
}

async function lookups(page, width, dir, origin) {
  const ids = ['3367316265315015017', '3367316265315015018']
  assert.equal(Number(ids[0]), Number(ids[1]))
  const panel = page.getByRole('region', { name: 'Fink lookup' })
  const writes = []
  page.on('request', (req) => {
    if (req.url() === origin + '/api/fink' && req.method() === 'POST')
      writes.push(req.postDataJSON().operation)
  })
  await importFile(page, { ...sample, version: '1', body: 'EP260321a: ' + sample.body })
  await page.getByRole('link', { name: /44075.*EP260321a/ }).click()
  await expect(panel).toContainText('Synthetic')
  const reportUrl = page.url()
  const selected = new URLSearchParams(new URL(reportUrl).hash.slice(1))
  const revision = selected.get('revision')
  const report = selected.get('report')
  const path = origin + '/api/fink/' + revision + '/' + report + '/'
  const token = (await fetch(origin + '/api/events')).headers.get('x-import-token')
  const post = async (overrides) => {
    const reply = await fetch(origin + '/api/fink', {
      method: 'POST',
      headers: { Origin: origin, 'Content-Type': 'application/json', 'X-Import-Token': token },
      body: JSON.stringify({
        revision,
        report,
        mode: 'synthetic',
        retain: true,
        operation: 'refresh',
        ...overrides,
      }),
    })
    assert.equal(reply.headers.has('x-import-token'), false)
    assert.equal(await reply.text(), '')
    return reply.status
  }
  for (const field of [
    { retain: false },
    { mode: 'live' },
    { url: 'https://invalid.example/' },
    { operation: { retry: '../private' } },
    { report: '?secret=hidden' },
  ])
    assert.equal(await post(field), 400)
  assert.equal((await fetch(path + 'latest')).status, 404)
  if (width === 1280) {
    const db = new DatabaseSync(join(dir, 'evidence.sqlite3'))
    const { cutoff } = db.prepare('SELECT cutoff FROM revisions WHERE handle=?').get(revision)
    const change = db.prepare('UPDATE revisions SET cutoff=? WHERE handle=?')
    try {
      change.run('2027-06-28T00:00:00.000000000Z', revision)
      assert.equal(await post({}), 400)
      change.run('2026-03-22T04:35:01.000000000Z', revision)
      assert.equal(await post({}), 404)
    } finally {
      change.run(cutoff, revision)
      db.close()
    }
  }
  assert.ok(!(await readdir(dir)).includes('fink.sqlite3'))
  if (width === 1280) {
    // Test the live retention prompt without a live transport. The server
    // still rejects live commands even if the client ignores the checkbox.
    const url = origin + '/api/events/' + revision
    const response = await fetch(url)
    const events = await response.json()
    await page.route(
      url,
      (route) =>
        route.fulfill({ json: { ...events, finkMode: 'live' }, headers: { 'X-Import-Token': token } }),
      { times: 1 },
    )
    await page.reload()
    await button(page, 'Refresh').click()
    await expect(panel.getByRole('checkbox')).toBeFocused()
    assert.deepEqual(writes, [])
    await page.reload()
    await expect(panel).toContainText('Synthetic')
  }
  await button(page, 'Refresh').click()
  await expect(panel).toContainText('Empty cone')
  await expect(panel).toContainText('04:35:00 UTC')
  const empty = page.url()
  const view = async (url) => {
    const params = new URLSearchParams(new URL(url).hash.slice(1))
    const api =
      origin +
      '/api/fink/' +
      params.get('revision') +
      '/' +
      params.get('report') +
      '/' +
      params.get('fink')
    const reply = await fetch(api)
    assert.equal(reply.status, 200)
    assert.equal(reply.headers.has('x-import-token'), false)
    const data = await reply.json()
    assert.equal(data.mode, 'synthetic')
    assert.equal(data.handle, params.get('fink'))
    assert.equal(data.evaluation.scope.reportSha256, params.get('report'))
    return data
  }
  const before = await view(empty)
  assert.equal(before.attempts.length, 1)
  assert.equal(before.attempts[0].outcome, 'empty')
  assert.deepEqual(before.evaluation.spatial, [])
  // The initial publication has its own handle even when the reply and
  // start share a clock tick. Reopening it cannot expose the empty reply.
  await page.goto(reportUrl + '&fink=' + before.refresh)
  const summary = panel.locator('.lookup-summary')
  await expect(summary).toContainText('No usable response')
  await expect(summary).toContainText(/Missing page 1.*Cone/)
  await expect(summary).not.toContainText(/Received|Empty cone/)
  await expect(page.locator('.event-clock')).not.toContainText('Fink received')
  await panel.getByRole('link', { name: 'Assess this lookup' }).click()
  await expect(page.locator('.pin-info')).toContainText('No usable response')
  await page.goto(empty)
  await expect(summary).toContainText(/Empty cone page 1.*149\.9287/)
  await button(page, 'Refresh').focus()
  await page.keyboard.press('Enter')
  await expect(panel).toContainText('1 positional candidate')
  await expect(panel).toContainText('08:00:00 UTC')
  await expect(panel).toContainText('ZTFtest')
  await expect(panel).not.toContainText('44084')
  const found = page.url()
  const after = await view(found)
  assert.notEqual(after.refresh, before.refresh)
  assert.deepEqual(
    after.attempts.map((a) => a.query),
    [before.attempts[0].query, { history: 'ZTFtest' }],
  )
  assert.equal(after.evaluation.spatial[0].candidate, true)
  await screenshot(page, 'position', width, '0013')
  if (width === 1280) {
    // Exercise the live age indicator on the same saved offline data.
    // Returning to a visible tab can follow a clock jump while suspended.
    const url = origin + '/api/events/' + revision
    const events = await (await fetch(url)).json()
    await page.route(
      url,
      (route) =>
        route.fulfill({
          json: { ...events, finkMode: 'live' },
          headers: { 'X-Import-Token': token },
        }),
      { times: 1 },
    )
    await page.route(
      path + after.handle,
      (route) =>
        route.fulfill({
          json: { ...after, mode: 'live' },
        }),
      { times: 1 },
    )
    const start = Date.parse(after.lastSuccessAt)
    await page.clock.install({ time: new Date(start) })
    await page.reload()
    await expect(panel).toContainText('Less than an hour old')
    await page.clock.setSystemTime(new Date(start + 24 * 3600000 - 30000))
    await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')))
    const age = panel.getByText(/hour old| h old/)
    const visible = await age.textContent()
    await page.clock.fastForward(60000)
    assert.deepEqual([visible, await age.textContent()], ['23 h old', 'Out of date · 24 h old'])
    assert.deepEqual(writes, ['refresh', 'refresh'])
  }
  if (width === 390) {
    // Even if a projection mistakenly includes old conclusions, the limit
    // flag is authoritative. The received row must remain inspectable.
    await page.route(
      path + after.handle,
      (route) => route.fulfill({ json: { ...after, assessmentLimited: true, progress: 'stopped' } }),
      { times: 1 },
    )
    await page.reload()
    await expect(panel).toContainText('Assessment limit reached')
    await expect(panel).toContainText('Detection 123')
    await expect(panel).not.toContainText(/positional candidate|\d+ accepted|\d+ repeated/i)
  }
  await page.goBack()
  await expect(panel).toContainText('Empty cone')
  assert.equal(page.url(), empty)
  await expect(panel).not.toContainText('ZTFtest')
  await expect(panel.getByRole('link', { name: /cutout/ })).toHaveCount(0)
  assert.deepEqual(await view(empty), before)
  await panel.getByRole('link', { name: 'Open last saved' }).click()
  await expect(panel).toContainText('1 positional candidate')
  assert.equal(page.url(), found)

  await importFile(page, {
    circularId: 9205,
    format: 'text/plain',
    subject: 'Named ZTF source · synthetic control',
    body: 'ZTFnamed is a candidate. On 2026-03-22 at 07:35:25 UTC it measured g = 19.7 ± 0.2 mag.',
  })
  await page.getByRole('link', { name: /9205.*Named/ }).click()
  await button(page, 'Refresh').click()
  await expect(panel).toContainText('Attachment · Open')
  await expect(panel).toContainText('History page pending')
  await expect(panel).toContainText('Request timed out · Page 2')
  await expect(panel).toContainText(ids[0])
  await expect(panel).not.toContainText(ids[1])
  const partial = page.url()
  const first = await view(partial)
  assert.equal(first.evaluation.requests[0].nextPage, 2)
  await expect(summary).toContainText(/Missing page 2.*ZTFnamed/)
  assert.equal((await fetch(path + first.handle)).status, 404)
  await screenshot(page, 'partial', width, '0013')
  await button(page, 'Retry').click()
  await expect(panel).toContainText('Attachment · Ambiguous')
  const complete = await view(page.url())
  assert.equal(complete.refresh, first.refresh)
  await expect(summary).not.toContainText('Missing page')
  await expect(summary).toContainText(/Earlier.*Request timed out.*ZTFnamed/)
  const pages = complete.evaluation.requests[0].pages
  assert.deepEqual(
    pages.map((p) => p.detections[0].candid),
    ids,
  )
  assert.deepEqual(
    complete.attempts.map((a) => a.page),
    [1, 2, 2],
  )
  const choose = panel.getByRole('combobox', { name: 'ZTF detections' })
  const source = panel.getByRole('link', { name: /Fink science cutout/ })
  for (const [index, id] of ids.entries()) {
    await choose.selectOption({ index })
    await expect(panel).toContainText('Detection ' + id)
    await expect(source).toHaveAttribute(
      'href',
      'https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTFnamed&candid=' + id + '&kind=Science',
    )
    assert.ok(page.url().endsWith('&candid=' + id))
  }
  const exact = page.url()
  await page.reload()
  await expect(choose).toHaveValue('1')
  await expect(panel).toContainText('Detection ' + ids[1])
  await screenshot(page, 'named', width, '0013')
  await page.goBack()
  await expect(panel).toContainText('Detection ' + ids[0])
  assert.equal((await view(page.url())).handle, complete.handle)
  await expect(choose).toHaveValue('0')
  await expect(source).toHaveAttribute('href', new RegExp('candid=' + ids[0] + '&'))
  await page.goto(partial)
  await expect(panel).toContainText('Attachment · Open')
  await expect(panel).not.toContainText(ids[1])
  assert.deepEqual(writes, ['refresh', 'refresh', 'refresh', { retry: first.handle }])
  if (width === 1280) {
    await importFile(page, {
      circularId: 9206,
      format: 'text/plain',
      subject: 'Different object',
      body: 'ZTFother is a candidate.',
    })
    await page.getByRole('link', { name: /9206.*Different/ }).click()
    await button(page, 'Refresh').click()
    const earlier = panel.getByRole('link', { name: /Earlier evidence/ })
    await expect(earlier).toBeVisible()
    const a = page.url()
    const witness = await earlier.getAttribute('href')
    await earlier.click()
    await expect(panel).toContainText('Attachment · Ambiguous')
    await expect(choose).toHaveValue('1')
    await expect(source).toHaveAttribute(
      'href',
      'https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTFnamed&candid=' +
        ids[1] +
        '&kind=Science',
    )
    assert.equal(page.url(), exact)
    await page.goBack()
    await expect(earlier).toBeVisible()
    // The first page also has row zero. A mismatched ID or nonexistent
    // receipt row must never open that earlier detection or its image.
    for (const invalid of [witness.replace(ids[1], ids[0]), witness.replace('&row=0', '&row=1')]) {
      await page.goto(origin + '/' + invalid)
      await expect(page.getByRole('alert')).toContainText('Saved lookup unavailable')
      await expect(source).toHaveCount(0)
    }
    await page.goto(a)
    await expect(earlier).toBeVisible()
    await button(page, 'Retry').click()
    await expect(panel).toContainText('08:02:05 UTC')
    const b = await view(page.url())
    await button(page, 'Refresh').click()
    await expect(panel).toContainText('Rate limited')
    await page.goto(a)
    await expect(earlier).toBeVisible()
    await button(page, 'Retry').click()
    await expect(panel).toContainText('08:02:05 UTC')
    assert.deepEqual(await view(page.url()), b)
    await expect(page.getByRole('status')).toContainText('Please wait until 2026-03-22 08:05:00 UTC')
    await page.reload()
    await expect(panel).toContainText('08:02:05 UTC')
    await expect(page.locator('body')).not.toContainText('08:05:00 UTC')
  }
  const sent = writes.length
  const check = await reassess(page, found, width)
  assert.equal(writes.length, sent)
  return { empty, exact, second: ids[1], check }
}

async function setClock(page, mode, at) {
  const editor = page.locator('.event-clock')
  await editor.locator('summary').click()
  await editor.getByLabel('Replay mode').selectOption(mode)
  await editor.getByLabel('Report cutoff · UTC').fill(at)
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  await button(page, 'View reports').click()
  await expect(editor.locator('summary')).toContainText(
    { public: 'Public by', archive: 'Archive reconstruction', received: 'Received by' }[mode],
  )
}

async function reassess(page, found, width) {
  const body = 'EP260321a: ' + sample.body
  const assess = page.getByRole('link', { name: 'Assess this lookup' })
  await page.goto(found)
  await assess.click()
  const event = page.getByRole('link', { name: /EP260321a 1 assessment/ })
  await expect(event).toBeVisible()
  await expect(page.locator('.event-review')).toHaveCount(0)
  await page.goBack()
  await expect(assess).toBeFocused()
  await assess.click()
  const search = page.getByRole('searchbox')
  await search.fill('ZTFtest')
  await button(page, 'Apply').click()
  await expect(event).toContainText('ZTFtest')
  const filtered = page.url()
  await event.click()
  await page.getByRole('link', { name: 'Open position passage' }).click()
  await expect(page.locator('#passage')).toContainText('149.9287')
  const clock = page.locator('.event-clock summary')
  await expect(clock).toContainText('08:00:00 UTC')
  assert.ok(page.url().startsWith(filtered + '&report='))
  await page.reload()
  await expect(clock).toContainText('08:00:00 UTC')
  const report = page.url()
  await setClock(page, 'archive', '2026-03-22T04:32:32.742Z')
  await expect(search).toHaveValue('')
  await expect(page.locator('body')).not.toContainText('ZTFtest')
  assert.doesNotMatch(page.url(), /lookup=|report=|ZTFtest/)
  await expect(page.locator('#lookup,.event-review')).toHaveCount(0)
  await page.goBack()
  await expect(clock).toBeFocused()
  assert.equal(page.url(), report)
  for (const [name, destination] of [
    ['Reports only', search],
    ['Saved lookup · GCN 44075', assess],
  ]) {
    const source = page.getByRole('link', { name, exact: true })
    await source.click()
    await expect(destination).toBeVisible()
    await page.goBack()
    await expect(source).toBeFocused()
    assert.equal(page.url(), report)
  }
  await page.getByRole('link', { name: '← Events' }).click()
  await expect(search).toHaveValue('ZTFtest')
  await expect(event).toContainText('ZTFtest')
  assert.equal(page.url(), filtered)
  await page.getByRole('link', { name: 'Reports only' }).click()
  await expect(search).toHaveValue('')
  await expect(clock).toContainText('04:33:00 UTC')
  await expect(page.locator('body')).not.toContainText('ZTFtest')
  assert.ok(!page.url().includes('ZTFtest') && !page.url().includes('&lookup='))
  await page.goto(found)
  await expect(clock).toContainText(/Report cutoff.*04:33:00 UTC.*Fink.*08:00:00 UTC/)
  await assess.click()
  await event.click()
  const original = page.url()
  assert.ok(original.includes('/2026-03-22T08:00:00Z&event='))
  await expect(page.getByRole('link', { name: /ZTFtest Unresolved/ })).toBeVisible()
  await importFile(page, {
    ...sample,
    version: '2',
    body: body + ' ' + body.replace('149.9287', '155'),
  })
  await expect(page.getByRole('status')).toContainText('44075')
  const revised = page.url()
  await expect(page.locator('body')).not.toContainText('ZTFtest')
  await page.goto(found)
  const latest = page.getByRole('link', { name: 'Assess with latest reports' })
  await latest.click()
  await expect(event).toBeVisible()
  await page.goBack()
  await expect(latest).toBeFocused()
  await latest.click()
  await event.click()
  await page.getByRole('link', { name: /ZTFtest Disputed/ }).click()
  const panel = page.getByRole('region', { name: 'Decision evidence' })
  await expect(panel).toContainText('Circles are disjoint')
  await expect(panel).toContainText('≈ 2.7000″ · Centre inside')
  await expect(panel).toContainText('Rival centres ≈ 18256.1945″ apart')
  await expect(panel).toContainText('Timing unresolved')
  const selected = page.url()
  assert.ok(selected.startsWith(revised + '&lookup='))
  await screenshot(page, 'circles', width, '0017')
  const selector = panel.getByRole('combobox', { name: 'Detection comparisons' })
  await selector.selectOption({ index: 1 })
  await expect(panel).toContainText('Centre outside')
  assert.equal(page.url(), selected + '&observation=1')
  await page.reload()
  await expect(selector).toHaveValue('1')
  const measurement = panel.getByRole('link', { name: 'Detection 123' })
  await measurement.click()
  await expect(page.getByText('Detection 123')).toBeVisible()
  assert.equal(page.url(), found + '&d=0&candid=123')
  await page.goBack()
  await expect(measurement).toBeFocused()
  await expect(selector).toHaveValue('1')
  await panel.getByRole('link', { name: /GCN 44075 · v2.*Claim/ }).click()
  await expect(page.locator('#passage blockquote')).toContainText('155 deg')
  assert.equal(page.url().split('&report=')[0], selected.split('&event=')[0])
  await page.goto(original)
  await expect(page.getByRole('link', { name: /ZTFtest Unresolved/ })).toBeVisible()
  await expect(page.locator('body')).not.toContainText('Disputed')
  await page.goto(original.replace('08:00:00Z', '07:59:59Z'))
  await expect(page.getByRole('alert')).toContainText('Assessment unavailable')
  await expect(page.locator('body')).not.toContainText('ZTFtest')
  const { origin, hash } = new URL(original)
  const params = new URLSearchParams(hash.slice(1))
  const api = origin + '/api/events/' + params.get('revision') + '/lookup/' + params.get('lookup')
  const scoped = await (
    await fetch(api + '?name=ZTFtest&instrument=ZTF', { signal: AbortSignal.timeout(5000) })
  ).json()
  assert.equal('visit' in scoped, false)
  assert.equal(scoped.eventIndex.visible.length, 1)
  for (const [url, headers, status] of [
    [api, { Origin: 'null' }, 403],
    [api + '?at=2026-03-22T07:59:59Z', {}, 404],
    [api + '?at=2026-03-22T08:00:00Z&clock=public', {}, 400],
    [api.replace('08:00:00Z', '08:00:01Z'), {}, 404],
    [api.replace(/\/[0-9a-f]{32}\/2026-/, '/latest/2026-'), {}, 404],
  ]) {
    const response = await fetch(url, { headers })
    assert.equal(response.status, status)
    assert.equal(response.headers.has('x-import-token'), false)
    assert.equal(await response.text(), '')
  }
  return selected
}

async function disputedRows(page) {
  const body =
    'EP260321a: ' +
    sample.body.replace('10 arcsec', '9 arcsec') +
    ' ZTFfirst is a candidate. ZTFvariant is a candidate.'
  await importFile(page, { ...sample, body, version: '1' })
  await page.getByRole('link', { name: /44075.*EP260321a/ }).click()
  await button(page, 'Refresh').click()
  await expect(page.getByText(/Request timed out · Page 1/)).toBeVisible()
  const partial = page.url()
  await importFile(page, { ...sample, body: 'The position is unavailable.', version: '2' })
  await expect(page.getByRole('status')).toContainText('44075')
  await page.goto(partial)
  await button(page, 'Retry').click()
  await expect(page.getByText('Requests complete')).toBeVisible()
  const complete = page.url()
  const event = page.getByRole('link', { name: /EP260321a 1 assessment/ })
  const panel = page.getByRole('region', { name: 'Decision evidence' })
  await page.getByRole('link', { name: 'Assess this lookup' }).click()
  await event.click()
  await page.getByRole('link', { name: /ZTFtest Disputed/ }).click()
  const other = panel.getByRole('link', { name: /ZTFvariant/ })
  await other.click({ timeout: 5000 })
  await expect(page.locator('.measurement')).toContainText('ZTFvariant')
  assert.equal(page.url(), complete + '&d=2&candid=123')
  await page.goBack()
  await expect(other).toBeFocused()
  await page.getByText(/Earlier decisions/).click()
  await page.getByRole('link', { name: /ZTFtest Unresolved/ }).click()
  await expect(panel).toContainText('04:35:00 UTC')
  await expect(other).toHaveCount(0)
  await page.goto(complete)
  await page.getByRole('link', { name: 'Assess with latest reports' }).click()
  await event.click()
  await page.getByRole('link', { name: /ZTFtest Unresolved/ }).click()
  await expect(panel).toContainText('No eligible circle')
  await expect(panel).not.toContainText(/Centre inside|Centre outside/)
  const original = panel.getByRole('link', { name: 'Detection 123' })
  await original.click({ timeout: 5000 })
  await expect(page.locator('.measurement')).toContainText('ZTFtest')
  assert.equal(page.url(), complete + '&d=1&candid=123')
  await page.goBack()
  await expect(original).toBeFocused()
  await panel.getByRole('link', { name: /GCN 44075 · v1.*Claim/ }).click()
  await expect(page.locator('#passage blockquote')).toContainText('9 arcsec')
}

const localPosition = 'EP261018d: EP/FXT RA 203.127 deg, Dec +30.118 deg (J2000), radius 12 arcsec'
const remotePosition = 'EP261019a: EP/FXT RA 119.7105 deg, Dec +29.6034 deg (J2000), radius 17 arcsec'

async function checkPassage(page, number, passage) {
  await expect(page.getByText('GCN Circular ' + number + ' · Current')).toBeVisible()
  await expect(page.getByRole('blockquote').filter({ hasText: passage })).toHaveText(passage)
  await expect(
    page.getByText('body · UTF-8 bytes [0, ' + Buffer.byteLength(passage) + ')'),
  ).toBeVisible()
  await expect(page.locator('body')).not.toContainText('EP260321a')
}

async function pinPassage(page, name, number, passage) {
  await page.locator('.event-entry').filter({ hasText: name }).click()
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
  const event = page.url()
  assert.match(event, /#revision=[a-f0-9]{32}&event=[a-f0-9]{64}$/)
  await page
    .locator('.lineage .citation')
    .filter({ hasText: 'GCN ' + number })
    .click()
  await checkPassage(page, number, passage)
  const report = page.url()
  assert.match(report, /#revision=[a-f0-9]{32}&report=[a-f0-9]{64}$/)
  assert.equal(report.split('&report=')[0], event.split('&event=')[0])
  return { name, number, passage, event, report }
}

async function gcnImport(page, width, origin) {
  const api = origin + '/api/gcn'
  const progress = api + '/progress'
  const initial = await fetch(progress)
  const token = initial.headers.get('x-import-token')
  assert.ok(token)
  assert.deepEqual(await initial.json(), { mode: 'synthetic', snapshot: null })
  const command = { mode: 'synthetic', retain: true, operation: { import: ['782'] } }
  for (const body of [
    { ...command, mode: 'live' },
    { ...command, retain: false },
    { ...command, url: 'https://invalid.example/' },
    { ...command, operation: { import: ['1', '2?token=hidden'] } },
    { ...command, operation: { import: [782] } },
    { ...command, operation: { import: Array(11).fill('1') } },
    { ...command, operation: { import: [] } },
    { ...command, operation: { discover: { page: 9 } } },
    [command.mode, command.retain, command.operation],
  ]) {
    const response = await fetch(api, {
      method: 'POST',
      headers: { Origin: origin, 'Content-Type': 'application/json', 'X-Import-Token': token },
      body: JSON.stringify(body),
    })
    assert.equal(response.status, 400)
    assert.equal(response.headers.has('x-import-token'), false)
    assert.equal(await response.text(), '')
  }
  const posts = []
  page.on('request', (request) => {
    if (request.url() === api) posts.push(request.postDataJSON())
  })
  const check = button(page, 'Check archive')
  await expect(page.getByRole('heading', { name: 'No events yet' })).toBeVisible()
  const gcn = page.getByRole('link', { name: 'GCN', exact: true })
  const box = await gcn.boundingBox()
  assert.ok(box.width >= 44 && box.height >= 44)
  if (width === 1280) {
    await page.route(
      progress,
      (route) =>
        route.fulfill({
          json: { mode: 'live', snapshot: null },
          headers: { 'X-Import-Token': token },
        }),
      { times: 1 },
    )
    await page.getByRole('link', { name: 'Import by GCN number or archive' }).click()
    await expect(page.getByRole('checkbox')).not.toBeChecked()
    await expect(page.locator('.gcn')).toContainText('gcn.nasa.gov')
    await check.click()
    assert.equal(await page.getByRole('checkbox').evaluate((node) => node.validity.valueMissing), true)
    await page.reload()
  } else await page.getByRole('link', { name: 'GCN', exact: true }).click()
  await expect(page.getByText('No GCN requests yet')).toBeVisible()
  await expect(page.getByText(/Synthetic data/)).toBeVisible()
  await screenshot(page, 'gcn-empty', width, '0012')
  const input = page.getByLabel('Circular numbers')
  await input.fill('007, ../1')
  await button(page, 'Fetch numbers').click()
  assert.equal(await input.evaluate((node) => node.validity.customError), true)
  assert.deepEqual(posts, [])
  assert.equal((await (await fetch(progress)).json()).snapshot, null)
  await importFile(page, {
    circularId: '711',
    subject: 'Synthetic local observation',
    format: 'text/plain',
    body: localPosition + '.',
  })
  await expect(page.locator('.rows li')).toHaveCount(1)
  const local = await pinPassage(page, 'EP261018d', '711', localPosition)
  await gcn.click()
  await input.fill('782, 002')
  await button(page, 'Fetch numbers').click()
  await expect(page.getByRole('heading', { name: 'Partial results' })).toBeVisible()
  await expect(page.locator('.gcn-status')).toContainText('1 report with gaps')
  await expect(page.locator('.gcn-problems')).toContainText('GCN 782 · v1 · Wrong version returned')
  await expect(page.locator('.gcn-report')).toContainText(/2 new receipts.*1 rejected.*0 failed/)
  assert.deepEqual(posts, [{ ...command, operation: { import: ['782', '002'] } }])
  const { snapshot } = await (await fetch(progress)).json()
  assert.deepEqual(snapshot.pending, [{ number: '782', version: '1' }])
  assert.equal(snapshot.lastSuccessAt, null)
  assert.equal(JSON.stringify(snapshot).includes('validator'), false)
  await screenshot(page, 'gcn-partial', width, '0012')
  await page.getByRole('link', { name: /Open saved events/ }).click()
  await expect(page.locator('.rows li')).toHaveCount(3)
  await expect(page.locator('.event-entry')).toHaveCount(2)
  await expect(page.locator('.rows')).toContainText('GCN 002')
  await expect(page.getByRole('link', { name: /GCN 782.*Version 2/ })).toBeVisible()
  const pin = page.url()
  const remote = await pinPassage(page, 'EP261019a', '002', remotePosition)
  assert.notEqual(local.event.split('&event=')[1], remote.event.split('&event=')[1])
  return { pin, details: [local, remote], run: snapshot.run.id, posts }
}

async function resumeAcrossBack(page, origin) {
  const api = origin + '/api/gcn'
  const release = Promise.withResolvers()
  const hold = async (route) => {
    await release.promise
    await route.continue()
  }
  const saved = page.getByRole('link', { name: /Open saved events/ })
  const resume = button(page, 'Resume')
  async function navigate() {
    await Promise.all([page.waitForRequest(api, { timeout: 4000 }), resume.click({ timeout: 4000 })])
    await saved.press('Enter', { timeout: 4000 })
    await expect(page.locator('.rows li')).toHaveCount(3)
    await page.goBack({ timeout: 4000 })
    await expect(saved).toBeFocused()
    await expect(resume).toBeDisabled()
    release.resolve()
    await expect(page.getByText('Action complete')).toBeVisible()
  }
  let deadline
  try {
    const timeout = new Promise((_, reject) => {
      deadline = setTimeout(() => reject(Error('Timed out testing GCN navigation during resume')), 15000)
    })
    await Promise.race([page.route(api, hold, { times: 1 }).then(navigate), timeout])
  } finally {
    release.resolve()
    clearTimeout(deadline)
    await page.unroute(api, hold)
  }
}

async function gcnResume(page, width, origin, dir, { pin, details, run, posts }) {
  const progress = origin + '/api/gcn/progress'
  const read = async () => (await (await fetch(progress)).json()).snapshot
  for (const { event, name, report, number, passage } of details) {
    await page.goto(event)
    await expect(page.getByRole('heading', { name, exact: true })).toBeVisible()
    assert.equal(page.url(), event)
    await page.goto(report)
    await page.reload()
    await checkPassage(page, number, passage)
    assert.equal(page.url(), report)
  }
  await page.goto(origin + '/#gcn')
  await page.reload()
  await expect(page.locator('.gcn-problems')).toContainText('Wrong version')
  await expect(page.locator('.gcn-top')).toContainText(/Current checkpoint.*Capture incomplete/)
  const first = (await read()).run
  assert.equal(first.id, run)
  assert.equal(posts.length, 1)
  const resume = button(page, 'Resume')
  await resumeAcrossBack(page, origin)
  assert.equal(posts.length, 2)
  assert.deepEqual(posts[1].operation, { resume: run })
  const restored = await read()
  assert.equal(restored.gapCount, 0)
  await expect(page.locator('.gcn-top')).not.toContainText('Capture incomplete')
  assert.equal(restored.run.attempts.length, 1)
  assert.deepEqual(restored.run.attempts[0].request, { circular: { number: '782', version: '1' } })
  await expect(page.locator('.gcn-time')).toContainText('Under 1 h old')
  if (width === 1280) {
    const token = (await fetch(progress)).headers.get('x-import-token')
    const stale = await fetch(origin + '/api/gcn', {
      method: 'POST',
      headers: { Origin: origin, 'Content-Type': 'application/json', 'X-Import-Token': token },
      body: JSON.stringify({ mode: 'synthetic', retain: true, operation: { resume: run } }),
    })
    assert.equal(stale.status, 409)
    assert.equal((await read()).run.id, restored.run.id)
    // Lose the recovered historical file while its last successful check
    // still looks complete. Only the explicit recheck may repair this pin.
    const missing = restored.run.attempts[0].sha256
    assert.match(missing, /^[a-f0-9]{64}$/)
    await unlink(join(dir, 'blobs', missing))
    await page.getByRole('link', { name: /Open saved events/ }).click()
    await expect(page.getByRole('alert')).toContainText('Revision unavailable')
    await page.getByRole('link', { name: 'GCN', exact: true }).click()
    await page.getByText('Check for missing reports').click()
    assert.equal((await read()).run.id, restored.run.id)
    await resume.click()
    await expect(page.locator('.gcn-report')).toContainText('1 repeated')
    const repaired = await read()
    assert.equal(repaired.run.attempts[0].sha256, missing)
    assert.equal(repaired.run.attempts[0].revalidatedFrom, null)
    await page.getByRole('link', { name: /Open saved events/ }).click()
    await expect(page.locator('.rows li')).toHaveCount(4)
    await page.goBack()

    // The later repair of 002 also releases 51 in this same action.
    const prior = first.attempts.find((a) => a.request.circular?.number === '002')
    assert.match(prior.sha256, /^[a-f0-9]{64}$/)
    await unlink(join(dir, 'blobs', prior.sha256))
    await page.getByLabel('Circular numbers').fill('51, 002')
    await button(page, 'Fetch numbers').click()
    await expect(page.locator('.gcn-problems')).toContainText(
      'GCN 51 · Publication was pending at receipt',
    )
    await expect(page.locator('.gcn-report')).toContainText('1 pending at receipt')
    await expect(page.getByText('Action complete')).toBeVisible()
    await expect(page.locator('.gcn-status')).toContainText('0 pending')
  }
  await button(page, 'Check archive').click()
  await expect(page.getByText('Resume to confirm both pages are stable.')).toBeVisible()
  assert.equal((await read()).lastComplete, null)
  await resume.click()
  await expect(page.getByText('Both pages confirmed.')).toBeVisible()
  const complete = await read()
  assert.equal(complete.lastComplete.numbers.length, 10)
  assert.deepEqual(
    complete.run.attempts.slice(0, 2).map((item) => item.request.archive),
    ['first', 'second'],
  )
  assert.ok(complete.run.attempts.slice(0, 2).every((item) => item.revalidatedFrom))
  await expect(page.locator('.gcn-time')).toContainText('782, 002, 51, 913, 118')
  await screenshot(page, 'gcn-window', width, '0012')
  if (width === 1280) {
    const threshold = Date.parse(complete.lastComplete.checkedAt) + 24 * 3600000
    await page.clock.install({ time: new Date(threshold - 30000) })
    await page.reload()
    await expect(page.locator('.gcn-time')).toContainText('23 h old')
    await page.clock.fastForward(31000)
    await expect(page.locator('.gcn-time')).toContainText('Out of date · 24 h old')
    await page.getByLabel('Freshness warning').selectOption('48')
    await expect(page.locator('.gcn-time')).not.toContainText('Out of date')
    assert.equal((await read()).run.id, complete.run.id)
  }
  await page.getByRole('link', { name: /Open saved events/ }).click()
  await expect(page.locator('.rows li')).toHaveCount(12)
  await expect(page.getByRole('link', { name: /GCN 782.*Version 1.*Earlier/ })).toBeVisible()
  await page.goBack()
  await page.getByLabel('Circular numbers').fill('403, 009')
  await button(page, 'Fetch numbers').click()
  await expect(page.getByText('Import stopped')).toBeVisible()
  await expect(page.locator('.gcn-problems')).toContainText('Access denied')
  const stopped = await read()
  assert.equal(stopped.run.attempts.length, 1)
  assert.deepEqual(stopped.lastComplete, complete.lastComplete)
  assert.equal(stopped.lastSuccessAt, complete.lastSuccessAt)
  await expect(page.locator('.gcn-report')).toContainText(/0 new receipts.*0 rejected.*1 failed/)
  const count = posts.length
  const requests = []
  page.on('request', (request) => requests.push(request.url()))
  await page.goto(pin)
  await expect(page.locator('.rows li')).toHaveCount(3)
  await page.reload()
  await expect(page.locator('.rows li')).toHaveCount(3)
  await expect(page.locator('body')).not.toContainText('Access denied')
  assert.equal(requests.includes(progress), false)
  assert.equal(posts.length, count)
  assert.equal((await read()).run.id, stopped.run.id)
  await page.getByRole('link', { name: 'GCN', exact: true }).click()
  await page.getByLabel('Circular numbers').fill('429')
  await button(page, 'Fetch numbers').click()
  await expect(page.getByText('Retry deferred')).toBeVisible()
  const delayed = await read()
  await expect(page.locator('.gcn-report')).toContainText(
    'Retry from ' + delayed.retryAt.replace('T', ' ').replace('Z', ' UTC'),
  )
  const response = page.waitForResponse((r) => r.url() === origin + '/api/gcn')
  await resume.click()
  await response
  assert.equal((await read()).run.id, delayed.run.id)

  // Seed the tracked set in the disposable store instead of submitting
  // hundreds of batches. Keep the saved action and its cooldown intact.
  const db = new DatabaseSync(join(dir, 'evidence.sqlite3'))
  try {
    const row = db.prepare('SELECT data FROM gcn_checkpoint WHERE singleton=1').get()
    const state = JSON.parse(Buffer.from(row.data).toString())
    while (state.tracked.length < 4096) state.tracked.push(String(100000 + state.tracked.length))
    const data = Buffer.from(JSON.stringify(state))
    db.prepare('UPDATE gcn_checkpoint SET data=?, sha256=? WHERE singleton=1').run(
      data,
      createHash('sha256').update(data).digest('hex'),
    )
  } finally {
    db.close()
  }
  await page.reload()
  await expect(page.locator('.gcn-status')).toContainText('4096 tracked')
  await page.getByLabel('Circular numbers').fill('64422')
  const full = page.waitForResponse(origin + '/api/gcn', { timeout: 5000 })
  await button(page, 'Fetch numbers').click()
  const rejected = await full
  assert.equal(rejected.status(), 422)
  assert.equal(await rejected.headerValue('x-import-token'), null)
  await expect(page.getByRole('alert')).toContainText('4096')
  await expect(page.getByRole('alert')).toContainText(/already track/)
  assert.equal((await read()).run.id, delayed.run.id)
}

async function eventReview(page, width, origin, dir) {
  const api = origin + '/api/events'
  const read = async (tail = '') => {
    const response = await fetch(api + tail, { signal: AbortSignal.timeout(5000) })
    assert.equal(response.status, 200)
    assert.equal(response.headers.get('cache-control'), 'no-store')
    return response.json()
  }
  const entry = page.locator('.event-entry')
  const base = { ...sample, version: '1', body: 'EP260321a: ' + sample.body }
  // The workspace publishes the file before loading the pinned event list.
  const [published] = await Promise.all([
    page.waitForResponse(origin + '/api/import'),
    importFile(page, base),
  ])
  assert.equal(published.status(), 201)
  await expect(entry).toHaveCount(1)
  const start = await read('?name=ZTFtest')
  assert.equal(page.url(), origin + '/#revision=' + start.revision)
  assert.deepEqual(start.eventIndex.visible, [])
  assert.equal(start.visit.changes.length, 1)
  assert.equal(start.visit.previousRevision, null)
  const firstPin = await read('/' + start.revision)
  assert.equal('visit' in firstPin, false)
  const atCreation = '/' + start.revision + '?at=2026-03-22T04:32:32.742Z&clock='
  const localOnly = await read(atCreation + 'public')
  assert.equal(localOnly.cases.mode, 'strict-public')
  assert.deepEqual(localOnly.cases.reports, [])
  const inferred = await read(atCreation + 'archive')
  assert.equal(inferred.cases.mode, 'reconstruction')
  assert.equal(inferred.eventIndex.mapped, 1)
  assert.equal(inferred.assessment.events[0].openedAt, '2026-03-22T04:32:32.742Z')
  assert.equal(JSON.stringify(inferred).includes(start.cases.reports[0].sha256), false)
  for (const invalid of [
    '?clock=public',
    '?clock=public&clock=archive&at=2026-03-22T04:32:32Z',
    '?clock=archive&at=2016-12-30T23:59:60Z',
    '?at=2026-03-22T04:32:32.7419999999Z',
    '?at=2027-06-28T00:00:00Z',
  ]) {
    assert.equal((await fetch(api + '/' + start.revision + invalid)).status, 400)
  }
  const leap = await read(
    '/' +
      start.revision +
      '?at=2016-12-31T23:59:60.999999999Z&from=2016-12-31T23:59:60Z&until=2016-12-31',
  )
  assert.equal(leap.cases.cutoff, '2016-12-31T23:59:60.999999999Z')
  await setClock(page, 'public', '2026-03-22T04:32:32.742Z')
  await expect(entry).toHaveCount(0)
  await expect(page.locator('.rows li')).toHaveCount(0)
  await setClock(page, 'archive', '2026-03-22T04:32:32.742Z')
  await expect(entry).toHaveCount(1)
  await expect(page.locator('.event-marks').getByRole('button')).toHaveCount(1)
  await page.getByRole('searchbox').fill('EP260321a')
  await button(page, 'Apply').click()
  await expect(page).toHaveURL(/clock=archive&name=EP260321a/)
  await entry.click()
  await page.getByRole('link', { name: 'Open position passage' }).click()
  await page.reload()
  await expect(page.locator('#passage')).toContainText(position)
  await expect(page.locator('.warning')).toContainText('bias')
  await expect(page.locator('#lookup,.event-review,.archive')).toHaveCount(0)
  assert.ok(page.url().includes('report=' + inferred.cases.reports[0].payloadSha256))
  assert.ok(page.url().includes('clock=archive'))
  await page.goBack()
  await expect(page.locator('.event-sky')).toContainText('149.9287°')
  await page.goBack()
  await expect(entry).toBeFocused()
  await page.getByRole('link', { name: 'Clear', exact: true }).click()
  await expect(page.getByRole('searchbox')).toHaveValue('')
  const bare = page.url()
  assert.ok(bare.includes('clock=archive'))
  for (const [cutoff, basis] of [
    ['2026-03-22T04:32:32.741999999Z', 'createdOn'],
    [inferred.cases.cutoff, 'publicCapture'],
  ]) {
    const reports = [{ ...inferred.cases.reports[0], basis }]
    const cases = { ...inferred.cases, reports, cutoff }
    await page.route('**/api/events/**', (route) => route.fulfill({ json: { ...inferred, cases } }), {
      times: 1,
    })
    const response = page.waitForResponse('**/api/events/**')
    await page.goto(bare.replace(/&at=[^&]+/, '&at=' + encodeURIComponent(cutoff)))
    await response
    await expect(page.getByRole('alert')).toBeVisible()
    await expect(entry).toHaveCount(0)
  }
  // Exercise the browser's public edition boundary with a controlled
  // response. The file itself remains ineligible for a public view.
  const edit = inferred.cases.cutoff
  for (const [cutoff, basis, editedOn, count] of [
    [edit, 'editedOn', edit, 1],
    ['2026-03-22T04:32:33Z', 'publicCapture', '2026-03-22T04:32:34Z', 0],
    ['2026-03-22T04:32:34Z', 'publicCapture', null, 1],
  ]) {
    const reports = [{ ...inferred.cases.reports[0], version: null, basis, editedOn }]
    const cases = { ...inferred.cases, reports, cutoff, mode: 'strict-public' }
    await page.route('**/api/events/**', (route) => route.fulfill({ json: { ...inferred, cases } }), {
      times: 1,
    })
    const response = page.waitForResponse('**/api/events/**')
    await page.goto(
      bare
        .replace('clock=archive', 'clock=public')
        .replace(/&at=[^&]+/, '&at=' + encodeURIComponent(cutoff)),
    )
    await response
    await expect(entry).toHaveCount(count)
    await expect(page.locator('.event-marks').getByRole('button')).toHaveCount(count)
    if (!count) await expect(page.getByRole('alert')).toBeVisible()
  }
  await page.goto(bare + '&name=hidden&report=' + start.cases.reports[0].sha256)
  await expect(page.getByRole('alert')).toContainText('Report unavailable')
  assert.equal(page.url(), bare)
  await page.getByRole('link', { name: 'Inspect local receipts' }).click()
  await expect(page.locator('.rows')).toContainText('Received')
  const publish = async (id, subject, body, version = 1, createdOn) => {
    await importFile(page, { circularId: id, subject, body, version, createdOn, format: 'text/plain' })
    await expect(page.getByRole('status')).toContainText(String(id))
  }
  const lookup = page.locator('.event-review')
  const acknowledge = button(page, 'Acknowledge this revision')
  const changes = page.locator('.visit-change')
  const ep = 'EP260321a'
  const grb = 'GRB 260321B'
  const point = 'GRB 260321B: SVOM/VT RA 25 deg, Dec 42 deg (J2000).'
  await publish(9801, ep, 'ZTFtest is a candidate.', 1, sample.createdOn + 1)
  await publish(9802, grb, point)
  await expect(lookup).toHaveCount(0)
  await page.getByRole('link', { name: 'Latest events' }).click()
  await expect(lookup).toContainText('2 new')
  const before = await read()
  assert.deepEqual(await read(atCreation.replace(start.revision, before.revision) + 'archive'), {
    ...inferred,
    revision: before.revision,
  })
  const review = page.url()
  await setClock(page, 'archive', '2026-03-22T04:32:32.743Z')
  await expect(lookup).toHaveCount(0)
  await entry.click()
  await page.getByRole('link', { name: /ZTFtest Supported/ }).click()
  await expect(page.locator('#decision')).toContainText('04:32:32.743 UTC')
  const archived = page.url()
  await page.locator('#decision .citation').first().click()
  await expect(page.locator('#passage')).toContainText('ZTFtest')
  assert.ok(page.url().includes('clock=archive'))
  await page.goBack()
  await expect(page.locator('#decision')).toBeVisible()
  assert.equal(page.url(), archived)
  await page.goto(review)
  await expect(lookup).toContainText('2 new')
  if (width === 1280) {
    // A forged earlier cutoff inside the saved evaluation must not shrink a
    // complete report pin. An explicit prefix still verifies independently.
    const db = new DatabaseSync(join(dir, 'evidence.sqlite3'))
    const { evaluation } = db
      .prepare('SELECT evaluation FROM revisions WHERE handle=?')
      .get(before.revision)
    const update = db.prepare('UPDATE revisions SET evaluation=? WHERE handle=?')
    try {
      const altered = { ...JSON.parse(evaluation), cutoff: start.cases.cutoff }
      update.run(JSON.stringify(altered), before.revision)
      const response = await fetch(api + '/' + before.revision, { signal: AbortSignal.timeout(5000) })
      assert.equal(response.status, 404)
      assert.deepEqual(
        await read('/' + before.revision + '?at=' + encodeURIComponent(start.cases.cutoff)),
        { ...firstPin, revision: before.revision },
      )
    } finally {
      update.run(evaluation, before.revision)
      db.close()
    }
  }
  await page.reload()
  await lookup.locator('summary').first().click()
  await expect(acknowledge).toBeEnabled()
  assert.equal((await read()).visit.previousRevision, null)
  await acknowledge.click()
  await expect(page.getByRole('status')).toContainText('Visit recorded')
  assert.equal((await read()).visit.previousRevision, before.revision)
  const withdrawal = 'We withdraw the candidacy of ZTFtest in GCN 9801 version 1.'
  await publish(9803, ep, withdrawal)
  await publish(9802, grb, point.replace('25 deg', '22 deg'), 2)
  await publish(9804, 'EP261216b', 'EP261216b: FXT RA 70 deg, Dec 8 deg.')
  await publish(9805, 'EP260101a', 'EP260101a: FXT RA 149.93 deg, Dec 0.41 deg (J2000).')
  const pin = page.url()
  await page.getByRole('link', { name: 'Latest events' }).click()
  await expect(lookup).toContainText('2 new · 1 changed · 1 withdrawn')
  await expect(page.locator('.event-count')).toContainText('4 of 4 events · 3 mapped · 1 off map')
  await expect(entry.filter({ hasText: 'EP261216b' })).toContainText('verified J2000')
  await expect(page.locator('.event-marks').getByRole('button')).toHaveCount(2)
  await expect(page.locator('.event-symbol[aria-hidden]')).toHaveCount(width === 390 ? 1 : 0)
  await page.evaluate(() => document.fonts.ready)
  const chart = await page.locator('.event-plot').boundingBox()
  assert.ok(chart.x >= 0 && chart.x + chart.width <= width)
  if (process.env.WORKSPACE_SCREENSHOTS === '0018')
    await page.screenshot({
      path: resolve(
        '../../.gate-logs/ISSUE-0018/work-' + (width === 390 ? 'mobile' : 'desktop') + '.png',
      ),
    })
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  const marker = button(page, 'Choose from 2 positions')
  await marker.press('Enter')
  const picker = page.getByRole('dialog')
  await expect(picker.locator('button')).toHaveCount(3)
  await page.keyboard.press('Escape')
  await expect(marker).toBeFocused()
  await marker.press('Space')
  await picker.getByRole('button', { name: /EP260321a/ }).click()
  await expect(page.getByRole('heading', { name: ep, exact: true })).toBeVisible()
  await expect(page.locator('.event-sky')).toContainText('149.9287°')
  const centred = await page.locator('.centred').boundingBox()
  const bounds = await page.locator('.event-marks').boundingBox()
  assert.ok(Math.abs(centred.x + centred.width / 2 - bounds.x - bounds.width / 2) < 1)
  assert.ok(Math.abs(centred.y + centred.height / 2 - bounds.y - bounds.height / 2) < 1)
  await page.goBack()
  await expect(marker).toBeFocused()

  const current = await read()
  const name = page.getByRole('searchbox')
  const apply = button(page, 'Apply')
  const opened = before.assessment.events.find((event) => event.members.includes('GRB260321B')).openedAt
  await name.fill(grb)
  if (width === 390) await page.locator('.event-filters summary').click()
  await page.getByLabel('Opened from · UTC').fill(opened)
  await page.getByLabel('Through · UTC').fill(opened)
  await page.getByLabel('Instrument', { exact: true }).selectOption('SVOM/VT')
  await page.getByLabel('Status', { exact: true }).selectOption('current')
  await apply.click()
  await expect(entry).toHaveCount(1)
  await expect(entry).toContainText('GRB260321B')
  const filtered = page.url()
  const params = new URLSearchParams(new URL(filtered).hash.slice(1))
  assert.equal(params.get('name'), grb)
  assert.equal(params.get('from'), opened)
  assert.equal(params.get('instrument'), 'SVOM/VT')
  await page.reload()
  await expect(name).toHaveValue(grb)
  await expect(entry).toHaveCount(1)
  await expect(lookup).toContainText('2 new · 1 changed · 1 withdrawn')
  await entry.press('Space')
  await expect(page.locator('.event-sky')).toContainText('22°')
  await expect(page.locator('.event-clock summary')).toContainText(
    current.cases.cutoff.replace('T', ' ').replace('Z', ' UTC'),
  )
  assert.equal(new URLSearchParams(new URL(page.url()).hash.slice(1)).get('name'), grb)
  const source = page.getByRole('link', { name: 'Open position passage' })
  await source.click()
  await expect(page.locator('#passage')).toContainText('RA 22 deg')
  await page.goBack()
  await expect(source).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(entry).toBeFocused()
  assert.equal(page.url(), filtered)
  await lookup.locator('summary').first().click()
  const loss = changes.filter({ hasText: 'ZTFtest' })
  await expect(loss).toContainText('Support withdrawn · EP260321a · ZTFtest')
  const updated = loss.getByRole('link', { name: ep, exact: true })
  await updated.click()
  await expect(page.getByRole('heading', { name: ep, exact: true })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(updated).toBeFocused()
  assert.equal(page.url(), filtered)
  await loss.locator('summary').click()
  const notice = loss.getByRole('link', { name: /GCN 9803/ })
  await notice.click()
  await expect(page.locator('#passage blockquote')).toHaveText(withdrawal)
  await page.goBack()
  await expect(notice).toBeFocused()
  const previous = loss.getByRole('link', { name: /Previous event/ })
  await previous.click()
  assert.ok(page.url().includes('#revision=' + before.revision + '&event='))
  await expect(page.getByRole('link', { name: /ZTFtest Supported/ })).toBeVisible()
  await expect(lookup).toHaveCount(0)
  await page.goBack()
  await expect(previous).toBeFocused()
  const changed = changes.filter({ hasText: 'Changed' })
  await changed.locator('summary').click()
  await expect(changed.getByRole('link', { name: /Replacement.*GCN 9802 · v2/ })).toBeVisible()

  // Another tab publishes while this comparison is open. An old
  // acknowledgement must not silently advance the saved publication.
  const token = (await fetch(api, { signal: AbortSignal.timeout(5000) })).headers.get('x-import-token')
  const post = (path, data) =>
    fetch(origin + path, {
      signal: AbortSignal.timeout(5000),
      method: 'POST',
      headers: { Origin: origin, 'X-Import-Token': token, 'Content-Type': 'application/json' },
      body: JSON.stringify(data),
    })
  const correction = {
    circularId: 9803,
    version: 2,
    subject: ep,
    body: 'The withdrawal was in error.',
    format: 'text/plain',
  }
  assert.equal(
    (await post('/api/events/acknowledge', { revision: current.revision, at: start.cases.cutoff }))
      .status,
    400,
  )
  assert.equal((await post('/api/import', base)).status, 201)
  await acknowledge.click()
  await expect(page.getByRole('alert')).toContainText('publication changed')
  assert.equal((await read()).visit.previousRevision, before.revision)
  await page.reload()
  await expect(page.locator('.revision').first()).toContainText(current.revision.slice(0, 8))
  await expect(lookup).toHaveCount(0)
  await page.getByRole('link', { name: 'Latest events' }).click()
  if (!(await lookup.evaluate((panel) => panel.open))) await lookup.locator('summary').first().click()
  await acknowledge.click()
  await expect(page.getByRole('status')).toContainText('Visit recorded')
  assert.equal((await post('/api/import', correction)).status, 201)
  await page.goto(pin)
  await expect(lookup).toHaveCount(0)
  await page.getByRole('link', { name: 'Latest events' }).click()
  await expect(lookup).toContainText('0 new · 1 changed · 0 withdrawn')
  await lookup.locator('summary').first().click()
  await changed.locator('summary').click()
  const replacement = changed.getByRole('link', { name: /Replacement.*GCN 9803 · v2/ })
  await replacement.click()
  await expect(
    page.getByRole('navigation', { name: 'Report versions' }).locator('[aria-current]'),
  ).toHaveText('Version 2 · Current')
  await page.goBack()
  await expect(replacement).toBeFocused()
  await page.getByRole('link', { name: 'Hide map' }).click()
  await expect(page.locator('.event-plot')).toHaveCount(0)
  await name.fill('ZTFtest')
  await apply.click()
  await expect(entry).toHaveCount(1)
  await entry.press('Enter')
  await expect(page.locator('.event-plot')).toHaveCount(0)
  await expect(source).toBeVisible()
  await page.goBack()
  await expect(entry).toBeFocused()

  const secondCentre = {
    ...base,
    circularId: 9810,
    body: 'EP260321a: WXT RA 77 deg, Dec 5 deg (J2000).',
  }
  const displayed = await read()
  await entry.click()
  await expect(source).toBeVisible()
  assert.equal((await post('/api/import', secondCentre)).status, 201)
  await page.goBack()
  await expect(entry).toBeFocused()
  await expect(lookup).toHaveCount(0)
  assert.ok(page.url().includes(displayed.revision))
  await expect(page.locator('.rows')).not.toContainText('GCN 9810')

  await page.goto(origin)
  const epRow = entry.filter({ hasText: ep })
  await epRow.press('Enter')
  const centre = page.getByRole('combobox', { name: 'Centre on position' })
  await centre.selectOption('1')
  await expect(page.locator('.event-sky')).toContainText('77°')
  const selected = page.url()
  const candidate = page.getByRole('link', { name: /ZTFtest Supported/ })
  await candidate.click()
  await expect(page.locator('#decision')).toBeFocused()
  const selectedDecision = page.url()
  await page.keyboard.press('Escape')
  await expect(candidate).toBeFocused()
  await expect(centre).toHaveValue('1')
  assert.equal(page.url(), selected)
  await page.keyboard.press('Escape')
  await expect(epRow).toBeFocused()
  await expect(lookup).toBeVisible()
  await epRow.press('Enter')
  await page.getByRole('link', { name: 'Hide map' }).click()
  await expect(page.getByRole('link', { name: 'Show map' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(epRow).toBeFocused()
  await expect(lookup).toBeVisible()
  await page.goto(selectedDecision.replace('&point=1', '&point=5'))
  await expect(page.getByRole('alert')).toHaveText('Position unavailable for this event.')
  await expect(page.locator('#decision')).toBeVisible()
  assert.equal(page.url(), selectedDecision.replace('&point=1', ''))
  await page.reload()
  await expect(page.locator('#decision')).toBeVisible()
  await page.goto(origin)
  await expect(lookup).toBeVisible()
  const anchored = await read()
  assert.equal((await post('/api/import', { ...secondCentre, circularId: 9811 })).status, 201)
  await name.fill(ep)
  await apply.click()
  await expect(entry).toHaveCount(1)
  await expect(lookup).toHaveCount(0)
  assert.ok(page.url().includes(anchored.revision))
  await expect(page.locator('.rows')).not.toContainText('GCN 9811')
  await page.goto(origin)
  await expect(page.locator('.rows')).toContainText('GCN 9811')
  await page.getByRole('link', { name: 'Hide map' }).click()
  await expect(page.locator('.event-plot')).toHaveCount(0)
  const latest = await read()
  const rewind = '/' + latest.revision + '?at=' + encodeURIComponent(start.cases.cutoff)
  const early = await read(rewind)
  assert.equal('visit' in early, false)
  assert.deepEqual(early, { ...firstPin, revision: latest.revision })
  assert.equal(JSON.stringify(early).includes('ZTFtest'), false)
  await page.locator('.event-clock summary').click()
  await page.getByLabel('Report cutoff · UTC').fill(start.cases.cutoff)
  await button(page, 'View reports').click()
  await expect(name).toHaveValue('')
  await expect(entry).toHaveCount(1)
  const past = page.url()
  await expect(lookup).toHaveCount(0)
  assert.equal(new URLSearchParams(new URL(past).hash.slice(1)).get('at'), start.cases.cutoff)
  await entry.click()
  await source.click()
  await page.reload()
  await expect(page.locator('#passage')).toContainText(position)
  await expect(page.locator('#lookup')).toHaveCount(0)
  assert.equal(new URLSearchParams(new URL(page.url()).hash.slice(1)).get('at'), start.cases.cutoff)
  const future = latest.assessment.events.find((event) => event.members.includes('EP261216b'))
  for (const id of [future.id, '0'.repeat(64)]) {
    await page.goto(past + '&name=ZTFfuture&instrument=FutureCam&event=' + id)
    await expect(page.getByRole('alert')).toHaveText('Event unavailable in this view.')
    assert.equal(page.url(), past)
    await expect(name).toHaveValue('')
    await expect(page.locator('body')).not.toContainText('FutureCam')
    await expect(page.locator('body')).not.toContainText('ZTFtest')
    await expect(page.locator('body')).not.toContainText('EP261216b')
    await expect(lookup).toHaveCount(0)
    await expect(entry).toHaveCount(1)
  }
  assert.deepEqual(await read('/' + start.revision), firstPin)
  if (width === 1280) {
    // Hold the acknowledgement reply after the commit. Returning to a
    // rewound view must invalidate the pending notice and any follow-up GET.
    await page.goto(origin)
    await lookup.locator('summary').first().click()
    const url = api + '/acknowledge'
    const release = Promise.withResolvers()
    const saved = Promise.withResolvers()
    const finished = Promise.withResolvers()
    const deadline = AbortSignal.timeout(15000)
    const timedOut = once(deadline, 'abort').then(() => {
      throw Error('Visit request timed out')
    })
    const hold = async (route) => {
      try {
        const reply = await route.fetch({ timeout: 5000 })
        saved.resolve(reply.status())
        await release.promise
        await route.fulfill({ response: reply })
      } catch (error) {
        saved.reject(error)
      } finally {
        finished.resolve()
      }
    }
    try {
      await page.route(url, hold, { times: 1 })
      await acknowledge.click()
      assert.equal(await Promise.race([saved.promise, timedOut]), 200)
      await page.goto(past)
      await expect(entry).toHaveCount(1)
      release.resolve()
      await Promise.race([finished.promise, timedOut])
      await expect(lookup).toHaveCount(0)
      await expect(page.getByRole('status')).toBeEmpty()
      await expect(button(page, 'Import')).toBeEnabled()
      assert.equal(page.url(), past)
      assert.deepEqual(await read(rewind), early)
    } finally {
      release.resolve()
      await page.unroute(url, hold)
    }
    await page.addInitScript(() => {
      HTMLCanvasElement.prototype.getContext = () => null
    })
    await page.goto(pin)
    await page.reload()
    await expect(page.locator('.event-plot')).toContainText('Sky view unavailable')
    await entry.filter({ hasText: ep }).press('Enter')
    await expect(source).toBeVisible()
  } else {
    // At this width A touches B and B touches C. The same three positions
    // form one connected footprint even when the bridge arrives last.
    for (const [i, ra] of [235, 190, 280].entries()) {
      const subject = 'EP26022' + (i + 1) + 'b'
      await publish(9820 + i, subject, subject + ': FXT RA ' + ra + ' deg, Dec -75 deg (J2000).')
    }
    await name.fill('EP26022')
    await apply.click()
    await expect(entry).toHaveCount(3)
    await expect(page.locator('.event-marks').getByRole('button')).toHaveCount(1)
    await button(page, 'Choose from 3 positions').click()
    await expect(picker.getByRole('button', { name: /EP26022/ })).toHaveCount(3)
  }
}

async function exercise(browser, width, height, comparison = false, scripted = false) {
  const dir = await mkdtemp(join(tmpdir(), 'replay-workspace-'))
  let server
  let context
  try {
    server = await start(dir, '0', scripted)
    const { origin, port } = server
    const oldToken = width === 1280 && !comparison && !scripted ? await boundaries(server) : undefined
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
    if (comparison === 'events') {
      page.setDefaultTimeout(7500)
      await eventReview(page, width, origin, dir)
      assert.deepEqual(errors, [])
      console.log('Passed event search, sky and report visits at ' + width + '×' + height)
      return
    }
    if (scripted === 'gcn') {
      page.setDefaultTimeout(5000)
      const state = await gcnImport(page, width, origin)
      await server.stop()
      server = undefined
      server = await start(dir, port, 'gcn')
      await gcnResume(page, width, origin, dir, state)
      assert.deepEqual(errors, [])
      console.log(
        'Passed GCN selection, restart, archive confirmation and pins at ' + width + '×' + height,
      )
      return
    }
    if (scripted === 'variants') {
      await disputedRows(page)
      assert.deepEqual(errors, [])
      console.log('Passed disputed and superseded lookup evidence at ' + width + '×' + height)
      return
    }
    if (scripted) {
      const { empty, exact, second, check } = await lookups(page, width, dir, origin)
      await server.stop()
      server = undefined
      await assert.rejects(async () => {
        server = await start(dir, port)
      })
      server = await start(dir, port, true)
      await page.goto(origin)
      await page.goto(check)
      await expect(page.getByText('Circles are disjoint')).toBeVisible()
      // The restarted synthetic clock gives two byte encodings of v1
      // the same receipt time. The lower digest becomes representative.
      const lookup = await page
        .getByRole('link', { name: /Saved lookup · GCN 44075/ })
        .getAttribute('href')
      const originalSource = lookup.split('&fink=')[0]
      const digest = new URLSearchParams(originalSource.slice(1)).get('report')
      const earlier = { ...sample, version: '1', body: 'EP260321a: ' + sample.body }
      await importFile(page, { body: earlier.body, ...earlier })
      await expect(page.getByRole('status')).toContainText('44075')
      const canonical = await page.getByRole('link', { name: /44075.*Version 1/ }).getAttribute('href')
      assert.notEqual(new URLSearchParams(canonical.slice(1)).get('report'), digest)
      await page.goto(origin + '/' + lookup)
      await page.getByRole('link', { name: 'Assess with latest reports' }).click()
      await page.getByRole('searchbox').fill('ZTFtest')
      await button(page, 'Apply').click()
      await expect(page.locator('.event-entry')).toContainText('ZTFtest')
      await page.getByRole('link', { name: /EP260321a 1 assessment/ }).click()
      await page.getByRole('link', { name: /ZTFtest Disputed/ }).click()
      await page.getByRole('link', { name: /GCN 44075 · v1.*Claim/ }).click()
      await expect(page.locator('#passage blockquote')).toContainText(position)
      assert.equal(page.url().split('&source=')[0], origin + '/' + originalSource)
      await expect(page.locator('body')).not.toContainText('ZTFtest')
      await page.getByText('File and publication digests').click()
      await expect(page.getByText(digest)).toBeVisible()
      await page.goto(exact)
      await expect(page.getByText('Detection ' + second)).toBeVisible()
      await page.goto(empty)
      await expect(page.getByText(/Empty cone/)).toBeVisible()
      await expect(page.locator('body')).not.toContainText(second)
      assert.deepEqual(errors, [])
      console.log('Passed Fink refresh, retry, exact IDs and saved results at ' + width + '×' + height)
      return
    }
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
    try {
      await context?.close()
    } finally {
      await server?.stop()
      await rm(dir, { recursive: true, force: true })
    }
  }
}

await oversizedRestart()
const browser = await chromium.launch()
try {
  await exercise(browser, 1280, 800, 'events')
  await exercise(browser, 390, 844, 'events')
  await exercise(browser, 1280, 800, false, 'gcn')
  await exercise(browser, 390, 844, false, 'gcn')
  await exercise(browser, 1280, 800, false, 'variants')
  await exercise(browser, 390, 844, false, 'variants')
  await exercise(browser, 1280, 800, false, true)
  await exercise(browser, 390, 844, false, true)
  await exercise(browser, 1280, 800, true)
  await exercise(browser, 390, 844, true)
  await exercise(browser, 1280, 800)
  await exercise(browser, 390, 844)
} finally {
  await browser.close()
}
