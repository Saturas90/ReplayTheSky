import { mkdirSync, mkdtempDisposableSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { LosslessNumber, stringify } from 'lossless-json'
import { expect, test } from 'vitest'
import { decodePosition } from '../../src/adapters/position'
import { decidePosition } from '../../src/core/position'

const centre = { origin: '  report/001:α  ', raDeg: 149.9287, decDeg: 0.4177 }
const position = {
  ...centre,
  frame: 'J2000',
  shape: 'circle',
  stationary: true,
  radius: { value: 10, unit: 'arcsec' },
  confidence: 0.9,
}

function decode(changes: object) {
  const root = resolve('.local')
  mkdirSync(root, { recursive: true })
  using dir = mkdtempDisposableSync(join(root, 'position-'))
  const file = join(dir.path, 'input.json')
  writeFileSync(file, stringify({ ...position, ...changes })!)
  return decodePosition(file)
}

function validated(changes: object) {
  const result = decode(changes)
  if (!result.ok) throw new Error(`${result.path}: ${result.reason}`)
  return result.value
}

test('a directory is rejected at the file boundary', () => {
  expect(decodePosition('.')).toStrictEqual({
    ok: false,
    path: 'path',
    reason: expect.stringMatching(/file/i),
  })
})

test('C06 reaches the decision as 180 arcseconds and exceeds the search cap', () => {
  const localization = validated({ radius: { value: 3, unit: 'arcmin' } })
  expect(Number(localization.radiusArcsec)).toBe(180)
  expect(decidePosition(localization)).toStrictEqual({
    deferred: true,
    reason: expect.stringMatching(/radius.*20/i),
  })
})

test.each([
  ['360', -90, 0],
  ['3.600e2', 90, 0],
  ['359.999999999999999', 0, 359.99999999999994],
  ['0', 0, 0],
] as const)('RA %s and Dec %s yield an in-range centre', (ra, decDeg, raDeg) => {
  const localization = validated({ raDeg: new LosslessNumber(ra), decDeg })
  expect(localization).toMatchObject({ raDeg, decDeg })
})

test.each([
  ['arcsec', '20', 20],
  ['arcsec', '19.999999999999999', 20],
  ['arcsec', '20.000000000000001', null],
  ['arcmin', '0.125', 7.5],
  ['arcmin', '0.33333333333333333', 20],
  ['arcmin', '0.33333333333333334', null],
  ['arcmin', '1e-325', Number.MIN_VALUE],
] as const)('decides from the exact %s value %s', (unit, token, radiusArcsec) => {
  const localization = validated({ radius: { value: new LosslessNumber(token), unit } })
  const decision = decidePosition(localization)
  if (radiusArcsec === null) {
    expect(decision).toStrictEqual({ deferred: true, reason: expect.stringMatching(/radius.*20/i) })
  } else {
    expect(decision).toStrictEqual({ ...centre, radiusArcsec })
  }
})

test('the search uses only the supplied centre and radius, independent of confidence', () => {
  const localization = validated({ confidence: 0.42, objectId: 'unrelated' })
  expect(localization.confidence).toBe(0.42)
  expect(decidePosition(localization)).toStrictEqual({ ...centre, radiusArcsec: 10 })
})

test.each([
  [{ stationary: false }, /stationary/i],
  [{ frame: 'unknown' }, /frame/i],
  [{ shape: 'ellipse' }, /circle/i],
  [{ radius: null }, /unknown.*radius|radius.*unknown/i],
] as const)('defers a valid unsupported localization %j', (changes, reason) => {
  expect(decidePosition(validated(changes))).toStrictEqual({
    deferred: true,
    reason: expect.stringMatching(reason),
  })
})

test.each([
  ['origin', { origin: 1 }],
  ['frame', { frame: false }],
  ['shape', { shape: null }],
  ['stationary', { stationary: 'false' }],
  ['raDeg', { raDeg: new LosslessNumber('360.00000000000001') }],
  ['raDeg', { raDeg: new LosslessNumber('-1e-500') }],
  ['decDeg', { decDeg: new LosslessNumber('90.000000000000001') }],
  ['decDeg', { decDeg: new LosslessNumber('-90.000000000000001') }],
  ['decDeg', { decDeg: '0' }],
  ['confidence', { confidence: new LosslessNumber('1e400') }],
  ['radius', { radius: undefined }],
  ['radius.value', { radius: { unit: 'arcsec', value: { isLosslessNumber: true, value: '10' } } }],
  ['radius.value', { radius: { unit: 'arcsec', value: 0 } }],
  ['radius.value', { radius: { unit: 'arcmin', value: -1 } }],
  ['radius.value', { radius: { unit: 'arcmin', value: 1e307 } }],
  ['radius.value', { radius: { unit: 'arcsec', value: new LosslessNumber('1e-400') } }],
  ['radius.unit', { radius: { value: 1, unit: 'unknown' } }],
] as const)('invalid %s takes precedence over deferral (%j)', (path, changes) => {
  expect(decode({ stationary: false, ...changes })).toStrictEqual({
    ok: false,
    path,
    reason: expect.stringMatching(/\S/),
  })
})
