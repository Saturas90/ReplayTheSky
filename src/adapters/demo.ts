import { existsSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { z } from 'zod'
import type { Replay } from '../core/snapshot'
import { readData, readStamp } from './files'

const text = z.string().trim().min(1).max(128)
const utc = z.iso
  .datetime()
  .regex(/T\d\d:\d\d:\d\d(?:\.\d{1,3})?Z$/)
  .transform(Date.parse)
const id = z.string().regex(/^[0-9]{1,32}$/)
const objectId = z.string().regex(/^[a-zA-Z0-9_-]{1,64}$/)
const direction = { raDeg: z.number().min(0).lt(360), decDeg: z.number().min(-90).max(90) }
const position = z.object({
  ...direction,
  instrument: text,
  radiusArcsec: z
    .number()
    .positive()
    .max(180 * 3600),
  confidence: z.number().positive().max(1),
  frame: z.literal('J2000'),
})
const kinds = ['Template', 'Science', 'Difference'] as const
const cutout = z.object({
  kind: z.enum(kinds),
  availableAt: utc,
  path: z.string(),
  sourceUrl: z.string(),
  sha256: z.string(),
})
const common = { availableAt: utc, label: text }
const circular = z.object({
  ...common,
  kind: z.literal('circular'),
  source: z.object({
    circularId: id,
    publishedAt: utc,
    url: z.string().optional(),
    provider: z.literal('NASA GCN').optional(),
  }),
  localizations: z.array(position).optional(),
  mentions: z
    .object({ objectId, observedAt: utc, band: text, assessment: z.literal('candidate') })
    .optional(),
})
const detection = z.object({
  ...common,
  ...direction,
  kind: z.literal('detection'),
  source: z.object({
    objectId,
    candid: id,
    url: z.string().optional(),
    provider: z.literal('ZTF via Fink').optional(),
  }),
  observedAt: utc,
  band: text,
  mag: z.number(),
  magError: z.number().nonnegative(),
  cutouts: z.array(cutout).max(kinds.length).optional(),
})
const demo = z.object({
  mode: z.literal('demo'),
  formatVersion: z.literal(1),
  initial: z
    .object({
      windowStart: utc,
      windowEnd: utc,
      cursor: utc,
      horizontalFovDeg: z.number().positive().max(360),
    })
    .refine((i) => i.windowStart <= i.cursor && i.cursor < i.windowEnd),
  event: z.object({ knownFrom: utc, name: text, mission: text, type: text }),
  entries: z.array(z.discriminatedUnion('kind', [circular, detection])).max(1000),
})
const samples = z.object({
  synthetic: z.literal(true),
  markers: z
    .array(
      z.object({
        ...direction,
        id: text,
        synthetic: z.literal(true),
        type: z.enum(['X-ray', 'Gamma-ray', 'Optical']),
      }),
    )
    .max(1000),
})

const fink = 'https://api.ztf.fink-portal.org/api/v1/'
function sourceLink(provided: string | undefined, expected: string) {
  if (provided !== undefined && provided !== expected) throw new Error('Unrecognized source URL')
  return expected
}

function stamps(
  dir: string,
  entry: z.infer<typeof detection>,
  knownFrom: number,
  images: Map<string, Buffer>,
) {
  const { candid, objectId } = entry.source
  return kinds.map((kind) => {
    const matches = entry.cutouts?.filter((c) => c.kind === kind) ?? []
    const stamp = matches.length === 1 ? matches[0] : undefined
    const availableAt = Math.max(knownFrom, entry.availableAt, stamp?.availableAt ?? 0)
    const expected = fink + 'cutouts?objectId=' + objectId + '&candid=' + candid + '&kind=' + kind
    const sourceUrl = stamp?.sourceUrl === expected ? expected : ''
    const filename = 'cutouts/' + candid + '_' + kind + '.png'
    let src = null
    if (stamp?.path === filename && sourceUrl) {
      const bytes = readStamp(dir, filename, stamp.sha256)
      if (bytes) {
        // Bind the route to this exposure and its earliest eligible snapshot.
        // The entire URL is the lookup key, including the immutable cutoff.
        src = '/api/' + filename + '?at=' + availableAt
        images.set(src, bytes)
      }
    }
    return { kind, availableAt, src, sourceUrl }
  })
}

const fallback = 'fixtures/ui'
export function loadDemo(directory: string) {
  if (resolve(directory).startsWith('\\\\')) throw new Error('A local demo directory is required')
  const dir = existsSync(join(directory, 'replay.json')) ? directory : fallback
  const { initial, event, entries } = demo.parse(readData(dir, 'replay.json'))
  const markers = existsSync(join(dir, 'sample-markers.json'))
    ? samples.parse(readData(dir, 'sample-markers.json')).markers
    : []
  const replay: Replay = { initial, event, markers, reports: [], measurements: [] }
  const images = new Map<string, Buffer>()
  for (const entry of entries) {
    const { availableAt, label } = entry
    if (entry.kind === 'circular') {
      const { circularId, publishedAt } = entry.source
      const url = sourceLink(entry.source.url, 'https://gcn.nasa.gov/circulars/' + circularId)
      if (replay.reports.some((r) => r.circularId === circularId))
        throw new Error('Duplicate circular ID')
      const positions = entry.localizations?.map((p) => ({ ...p, circularId, url, availableAt })) ?? []
      replay.reports.push({
        circularId,
        url,
        availableAt,
        publishedAt,
        label,
        positions,
        mention: entry.mentions,
      })
    } else {
      const { objectId, candid } = entry.source
      const { raDeg, decDeg, observedAt, band, mag, magError } = entry
      if (replay.measurements.some((d) => d.observation.candid === candid))
        throw new Error('Duplicate detection ID')
      const url = sourceLink(
        entry.source.url,
        fink +
          'objects?objectId=' +
          objectId +
          '&columns=i:candid,i:jd,i:fid,i:magpsf,i:sigmapsf,i:ra,i:dec&output-format=json',
      )
      const cutouts = stamps(dir, entry, event.knownFrom, images)
      const observation = { objectId, candid, raDeg, decDeg, observedAt, band, mag, magError, url }
      replay.measurements.push({ observation, availableAt, label, cutouts })
    }
  }
  replay.reports.sort(
    (a, b) => a.publishedAt - b.publishedAt || a.circularId.localeCompare(b.circularId),
  )
  replay.measurements.sort(
    ({ observation: a }, { observation: b }) =>
      a.observedAt - b.observedAt || a.candid.localeCompare(b.candid),
  )
  return { replay, images }
}
