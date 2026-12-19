import { test, expect } from 'vitest'
import * as fc from 'fast-check'
import { separation } from '../../src/core/angles'
import { plane, anchored } from '../../src/web/projection'
import { fraction, instant } from '../../src/web/timeline'

test.each([
  [149.9287, 0.4177, 149.9287041, 0.4184451, 2.6824],
  [303.73743, 81.77884, 303.7429, 81.7794, 3.463],
  [359.999, 0, 0.001, 0, 7.2],
  [0, 90, 135, 90, 0],
  [0, 89.999999, 180, 89.999999, 0.0072],
  [0, 0, 180, 0, 648000],
])('angular separation from (%d,%d) to (%d,%d)', (a, b, c, d, expected) => {
  const first = { raDeg: a, decDeg: b },
    second = { raDeg: c, decDeg: d }
  expect(Math.abs(separation(first, second) - expected)).toBeLessThan(0.01)
  expect(separation(second, first)).toBeCloseTo(expected, 3)
  expect(separation(first, second)).toBeCloseTo(separation(second, first), 8)
})

const rightAscension = fc.integer({ min: 0, max: 359_999_999 }).map((n) => n / 1e6)
const direction = fc.record({
  raDeg: rightAscension,
  decDeg: fc.integer({ min: -90_000_000, max: 90_000_000 }).map((n) => n / 1e6),
})

test.each([-90, 90])('RA is immaterial at declination %d', async (decDeg) => {
  const pole = { raDeg: 0, decDeg }
  await fc.assert(
    fc.property(rightAscension, direction, (raDeg, other) => {
      const samePole = { raDeg, decDeg }
      expect(separation(pole, samePole)).toBe(0)
      const distance = separation(pole, other)
      expect(separation(samePole, other)).toBe(distance)
      expect(separation(other, samePole)).toBe(distance)
      expect(distance).toBeCloseTo(Math.abs(decDeg - other.decDeg) * 3600, 8)
    }),
    {
      examples: [
        [135, { raDeg: 90, decDeg: 89.999999 }],
        [180, { raDeg: 0, decDeg: -decDeg }],
      ],
    },
  )
})

test('separation is symmetric and bounded for arbitrary directions, antipodes and close pairs', async () => {
  await fc.assert(
    fc.property(direction, direction, fc.integer({ min: 1, max: 999 }), (a, b, nanoDeg) => {
      const antipode = { raDeg: (a.raDeg + 180) % 360, decDeg: -a.decDeg }
      const offset = nanoDeg / 1e9
      const near = { ...a, decDeg: a.decDeg + (a.decDeg > 0 ? -offset : offset) }
      for (const other of [b, antipode, near]) {
        const distance = separation(a, other)
        expect(distance).toBeGreaterThanOrEqual(0)
        expect(distance).toBeLessThanOrEqual(648000)
        expect(separation(other, a)).toBeCloseTo(distance, 8)
      }
      expect(separation(a, antipode)).toBeCloseTo(648000, 8)
      expect(separation(a, near)).toBeCloseTo(offset * 3600, 8)
    }),
  )
})

test('north is up, increasing RA points left and the back hemisphere is clipped', () => {
  const p = plane({ raDeg: 0, decDeg: 0, fov: 90 }, 800, 400)
  const projected = p.project({ raDeg: 45, decDeg: 0 })!
  expect(projected.x).toBeCloseTo(0)
  expect(projected.y).toBeCloseTo(200)
  expect(p.inverse({ x: 400, y: 0 }).decDeg).toBeCloseTo(26.565051, 5)
  expect(p.project({ raDeg: 180, decDeg: 0 })).toBeNull()
})

test.each([
  [149.9287, 0.4177, 149.9287041, 0.4184451, 0.01476, 2.68236],
  [303.73743, 81.77884, 303.7429, 81.7794, 2.816, 2.016],
])('MAP2 fixed centre and offset at RA %d Dec %d', (raDeg, decDeg, ra, dec, east, north) => {
  const b = plane({ raDeg, decDeg, fov: 1 / 60 }, 300, 240)
  const v = b.project({ raDeg: ra, decDeg: dec })!
  expect(Math.abs(v.x - (150 - 5 * east))).toBeLessThan(0.05)
  expect(Math.abs(v.y - (120 - 5 * north))).toBeLessThan(0.05)
  const center = b.inverse({ x: 150, y: 120 })
  expect(separation(center, { raDeg, decDeg })).toBeLessThan(0.00001)
  const offset = b.inverse({ x: 150 - 5 * east, y: 120 - 5 * north })
  expect(separation(offset, { raDeg: ra, decDeg: dec })).toBeLessThan(0.01)
})

test.each([-90, 90])('the local field uses the zero meridian at pole %d', (decDeg) => {
  const b = plane({ raDeg: 137, decDeg, fov: 1 / 60 }, 300, 240)
  expect(b.inverse({ x: 150, y: 120 })).toEqual({ raDeg: 0, decDeg })
  const direction = { raDeg: 90, decDeg: Math.sign(decDeg) * (90 - 1 / 3600) }
  const p = b.project(direction)!
  expect(p.x).toBeCloseTo(145)
  expect(p.y).toBeCloseTo(120)
  expect(separation(b.inverse(p), direction)).toBeLessThan(0.00001)
})

test('inverse projection and anchored zoom stay at the pointer across the seam', async () => {
  await fc.assert(
    fc.property(
      fc.integer({ min: -88, max: 88 }),
      fc.integer({ min: 0, max: 360 }),
      fc.integer({ min: 0, max: 700 }),
      fc.integer({ min: 0, max: 400 }),
      (decDeg, raDeg, x, y) => {
        const cam = { raDeg, decDeg, fov: 90 },
          p = plane(cam, 700, 400)
        const mark = p.inverse({ x, y })
        const round = p.project(mark)!
        expect(round.x).toBeCloseTo(x, 6)
        expect(round.y).toBeCloseTo(y, 6)
        const still = anchored(cam, mark, { x, y }, 700, 400)
        expect(separation(still, cam)).toBeLessThan(0.01)
        const zoom = anchored({ ...cam, fov: 50 }, mark, { x, y }, 700, 400)
        const result = plane(zoom, 700, 400).project(mark)!
        expect(result.x).toBeCloseTo(x, 6)
        expect(result.y).toBeCloseTo(y, 6)
      },
    ),
    {
      examples: [
        [80, 0, 350, 25],
        [-80, 359, 350, 375],
      ],
    },
  )
})
test('UTC ruler maps edges, centre and initial cursor both ways', () => {
  const left = Date.parse('2026-03-21T08:00:00Z'),
    span = 108000000
  for (const [stamp, ratio] of [
    ['2026-03-21T08:00:00Z', 0],
    ['2026-03-21T23:00:00Z', 0.5],
    ['2026-03-22T08:01:00Z', 0.8005555555555556],
    ['2026-03-22T14:00:00Z', 1],
  ] as const) {
    const at = Date.parse(stamp)
    expect(fraction(at, left, span)).toBeCloseTo(ratio, 8)
    expect(instant(ratio * 970, 970, left, span)).toBeCloseTo(at, 1)
  }
})
