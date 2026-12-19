import { createHash } from 'node:crypto'
import { mkdirSync, mkdtempDisposableSync, readFileSync, writeFileSync } from 'node:fs'
import { get } from 'node:http'
import { join, resolve } from 'node:path'
import { crc32, deflateSync } from 'node:zlib'
import * as fc from 'fast-check'
import { LosslessNumber } from 'lossless-json'
import { expect, test } from 'vitest'
import { loadDemo } from '../../src/adapters/demo'
import { decodeJson } from '../../src/adapters/json'
import { createDemoServer } from '../../src/app/http'
import { separation } from '../../src/core/angles'
import { snapshot } from '../../src/core/snapshot'

const facts = readFileSync('fixtures/ui/replay.json', 'utf8')
const delivery = Date.parse('2026-03-22T08:00:00Z')
const second = Date.parse('2026-03-26T08:00:00Z')
const firstId = '3367316265315015017'
const otherId = '3371321755315015006'

function directory() {
  const root = resolve('.local')
  mkdirSync(root, { recursive: true })
  return mkdtempDisposableSync(join(root, 'adapter-test-'))
}

test('a clean checkout has a bounded demo with inclusive changes and reversible steps', async () => {
  using tmp = directory()
  const { replay } = loadDemo(tmp.path)
  const first = Date.parse('2026-03-21T13:02:00Z')
  const update = Date.parse('2026-03-22T04:35:00Z')
  const followup = Date.parse('2026-03-22T23:10:00Z')
  const initial = snapshot(replay)
  expect(initial).toMatchObject({ at: delivery + 60000, end: second })
  expect(initial.milestones.map((m) => m.at)).toEqual([first, update, delivery])
  expect(snapshot(replay, first - 1)).toMatchObject({ events: [], milestones: [] })
  expect(snapshot(replay, first).events[0].position).toMatchObject({ raDeg: 149.926, radiusArcsec: 20 })
  expect(snapshot(replay, update - 1).events[0].position?.radiusArcsec).toBe(20)
  expect(snapshot(replay, update).events[0].position).toMatchObject({
    raDeg: 149.9287,
    radiusArcsec: 10,
  })
  expect(JSON.stringify(snapshot(replay, delivery - 1))).not.toMatch(
    /ZTF|3367316265315015017|Optical candidate/,
  )
  const detection = snapshot(replay, delivery).events[0].detections[0]
  expect(detection).toMatchObject({ candid: firstId, inside: true })
  expect(detection.separation).toBeCloseTo(2.6824, 2)
  expect(detection.cutouts.map((c) => c.src)).toEqual([null, null, null])
  expect(snapshot(replay, delivery, 'prev').at).toBe(update)
  expect(snapshot(replay, delivery, 'next').at).toBe(followup)
  expect(snapshot(replay, followup - 1).events[0].reports).toHaveLength(2)
  expect(snapshot(replay, followup).events[0].detections).toHaveLength(1)
  const last = snapshot(replay, followup, 'next').events[0]
  expect(last.detections.map((d) => d.candid)).toEqual([firstId, otherId])
  expect(last.reports.at(-1)?.mention?.candid).toBe(firstId)

  const centre = replay.reports[1].positions[0]
  const { observation } = replay.measurements[0]
  observation.raDeg = centre.raDeg
  await fc.assert(
    fc.property(fc.integer({ min: 1, max: 19_999_999 }), (microArcsec) => {
      observation.decDeg = centre.decDeg + microArcsec / 3_600_000_000
      const distance = separation(centre, observation)
      centre.radiusArcsec = distance
      expect(snapshot(replay, delivery).events[0].detections[0].inside).toBe(true)
      centre.radiusArcsec = distance - Number.EPSILON * distance
      expect(snapshot(replay, delivery).events[0].detections[0].inside).toBe(false)
    }),
  )
})

test('changing future measurements, dates, labels and IDs leaves the earlier response identical', () => {
  using tmp = directory()
  writeFileSync(join(tmp.path, 'replay.json'), facts)
  const original = loadDemo(tmp.path).replay
  const edited = facts
    .replace(otherId, '9007199254740993')
    .replace('17.624', '14.2')
    .replace('New observation', 'Later delivery')
    .replace('2026-03-26T08:00', '2026-03-25T08:00')
    .replace('2026-03-26T07:43', '2026-03-25T07:43')
  writeFileSync(join(tmp.path, 'replay.json'), edited)
  const modified = loadDemo(tmp.path).replay
  expect(snapshot(modified, second)).not.toEqual(snapshot(original, second))
  expect(snapshot(modified)).toEqual(snapshot(original))
})

test('a rounded mention resolves only to a unique matching observation in its half-open second', () => {
  const { replay } = loadDemo('fixtures/ui')
  const [first, other] = replay.measurements
  const t = first.observation.observedAt
  const match = () => snapshot(replay, second).events[0].reports.at(-1)?.mention?.candid
  first.observation.observedAt = t - 500
  expect(match()).toBe(firstId)
  other.observation.observedAt = t
  expect(match()).toBeNull()
  first.observation.observedAt = t + 500
  expect(match()).toBe(otherId)
  other.observation.band = 'r'
  expect(match()).toBeNull()
})

test('numeric identifier tokens stay exact and invalid inputs cannot be silently reinterpreted', () => {
  using tmp = directory()
  const file = join(tmp.path, 'replay.json')
  const token = JSON.stringify(firstId)
  writeFileSync(file, facts.replace(token, firstId))
  expect(snapshot(loadDemo(tmp.path).replay).events[0].detections[0].candid).toBe(firstId)
  const adjacentId = '3367316265315015018'
  writeFileSync(
    file,
    facts
      .replace(token, firstId)
      .replace(JSON.stringify(otherId), adjacentId)
      .replace('"44068"', firstId)
      .replace('"44075"', adjacentId),
  )
  const { replay } = loadDemo(tmp.path)
  expect(replay.measurements.map((m) => m.observation.candid)).toEqual([firstId, adjacentId])
  expect(replay.reports.map((r) => r.circularId)).toEqual([firstId, adjacentId, '44084'])
  for (const invalid of [
    facts.replace(token, '1e10'),
    facts.replace(token, '12.0'),
    facts.replace('149.926', '360'),
    facts.replace('0.397', '-91'),
    facts.replace('2026-03-21T13:02', '2026-02-31T13:02'),
    facts.replace('{', '{"mode":"demo",'),
    facts.replace('"44068"', '"44068","url":"javascript:alert(1)"'),
  ]) {
    writeFileSync(file, invalid)
    expect(() => loadDemo(tmp.path)).toThrow()
  }
})

test('JSON decoding preserves decimal tokens and quoted text inside arrays', () => {
  const bytes = Buffer.from('[{"origin":"a:\\"b\\\\c","value":20.000000000000001,"quoted":"20"}]')
  expect(decodeJson(bytes)).toStrictEqual([
    { origin: 'a:"b\\c', value: new LosslessNumber('20.000000000000001'), quoted: '20' },
  ])
})

test.each([
  ['equal duplicate', Buffer.from('[{"value":1,"\\u0076alue":1}]')],
  ['conflicting duplicate', Buffer.from('{"value":1,"value":2}')],
  ['malformed JSON', Buffer.from('[1,]')],
  ['invalid UTF-8 inside a string', Buffer.from([0x22, 0xff, 0x22])],
] as const)('JSON decoding rejects %s', (_, bytes) => {
  expect(() => decodeJson(bytes)).toThrow()
})

// A synthetic grayscale control has the same format as a demo stamp.
function raster() {
  function chunk(name: string, data: Buffer) {
    const body = Buffer.concat([Buffer.from(name), data])
    const frame = Buffer.alloc(12 + data.length)
    frame.writeUInt32BE(data.length)
    body.copy(frame, 4)
    frame.writeUInt32BE(crc32(body), frame.length - 4)
    return frame
  }
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', Buffer.from('0000003f0000003f0800000000', 'hex')),
    chunk('IDAT', deflateSync(Buffer.alloc(63 * 64))),
    chunk('IEND', Buffer.alloc(0)),
  ])
}

test('an image needs its own delivery, matching local path and verified bytes', async () => {
  using tmp = directory()
  const png = raster()
  const path = 'cutouts/' + firstId + '_Science.png'
  const stamp = {
    kind: 'Science',
    path,
    availableAt: '2026-03-22T08:05:00Z',
    sourceUrl:
      'https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTF26aaonmha&candid=' +
      firstId +
      '&kind=Science',
    sha256: createHash('sha256').update(png).digest('hex'),
  }
  function read(changes: Partial<typeof stamp> = {}) {
    const data = JSON.parse(facts)
    data.entries.find((e: { kind: string }) => e.kind === 'detection').cutouts = [
      { ...stamp, ...changes },
    ]
    writeFileSync(join(tmp.path, 'replay.json'), JSON.stringify(data))
    return loadDemo(tmp.path)
  }
  const due = delivery + 300000
  const science = (demo: ReturnType<typeof read>, at = due) =>
    snapshot(demo.replay, at).events[0].detections[0].cutouts[1]
  expect(science(read()).src).toBeNull()
  mkdirSync(join(tmp.path, 'cutouts'))
  const corrupt = Buffer.from(png)
  corrupt[45] ^= 1
  writeFileSync(join(tmp.path, path), corrupt)
  expect(science(read({ sha256: createHash('sha256').update(corrupt).digest('hex') })).src).toBeNull()
  writeFileSync(join(tmp.path, path), png)
  expect(science(read({ sha256: '0'.repeat(64) })).src).toBeNull()
  expect(science(read({ path: '../' + path })).src).toBeNull()
  expect(science(read({ sourceUrl: stamp.sourceUrl.replace(firstId, otherId) })).src).toBeNull()
  const demo = read()
  expect(science(demo, due - 1)).toMatchObject({ src: null, sourceUrl: '' })
  expect(snapshot(demo.replay, delivery, 'next').at).toBe(due)
  const src = science(demo).src!
  expect(src).toEqual(science(demo, second).src)
  const server = createDemoServer(demo)
  await new Promise<void>((ready) => server.listen(0, '127.0.0.1', ready))
  try {
    const address = server.address()
    if (!address || typeof address === 'string') throw new Error('Loopback server unavailable')
    const root = 'http://127.0.0.1:' + address.port
    const response = await fetch(root + src)
    expect(response.headers.get('cache-control')).toBe('no-store')
    expect(Buffer.from(await response.arrayBuffer())).toEqual(png)
    expect((await fetch(root + src.replace(String(due), String(due - 1)))).status).toBe(404)
    const stepped = await fetch(root + '/api/view?at=' + delivery + '&step=next')
    expect(await stepped.json()).toEqual(snapshot(demo.replay, due))
    expect((await fetch(root + '/api/view?at=1.5')).status).toBe(400)
    expect(
      (await fetch(root + '/api/view', { headers: { Origin: 'https://example.com' } })).status,
    ).toBe(403)
    const badHost = await new Promise((resolve, reject) => {
      get(root + '/api/view', { headers: { Host: 'example.com' } }, (response) => {
        response.resume()
        resolve(response.statusCode)
      }).on('error', reject)
    })
    expect(badHost).toBe(403)
    expect((await fetch(root + '/.local/demo/replay.json')).status).toBe(404)
  } finally {
    await server[Symbol.asyncDispose]()
  }
})
