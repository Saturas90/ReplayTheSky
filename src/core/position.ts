import { compareNumber, splitNumber, type LosslessNumber } from 'lossless-json'
import type { Direction } from './view'

interface Labels {
  origin: string
  frame: string
  shape: string
  stationary: boolean
}

interface PositionInput extends Labels {
  raDeg: LosslessNumber
  decDeg: LosslessNumber
  confidence: LosslessNumber
  radius: { value: LosslessNumber; unit: string } | null
}

interface Localization extends Labels, Direction {
  confidence: number
  // Keep the exact decimal until the search cap has been applied.
  radiusArcsec: string | null
}

type Cone = Direction & { origin: string; radiusArcsec: number }
export type PositionResult =
  { ok: true; value: Localization } | { ok: false; path: string; reason: string }

// Scale the integer significand only. Even a very large exponent needs no power of ten.
function arcminutesToArcseconds(token: string): string {
  const { sign, digits, exponent } = splitNumber(token)
  return `${sign}${BigInt(digits) * 60n}e${exponent - digits.length + 1}`
}

export function normalizePosition(input: PositionInput): PositionResult {
  const { origin, frame, shape, stationary, radius } = input
  const ra = input.raDeg.value
  const dec = input.decDeg.value
  const endpoint = compareNumber(ra, '360')
  if (compareNumber(ra, '0') < 0 || endpoint > 0) {
    return { ok: false, path: 'raDeg', reason: 'Expected RA between 0 and 360 degrees' }
  }
  if (compareNumber(dec, '-90') < 0 || compareNumber(dec, '90') > 0) {
    return { ok: false, path: 'decDeg', reason: 'Expected Dec between -90 and 90 degrees' }
  }
  // An interior decimal can round up to 360. Keep it at the nearest in-range double.
  const raDeg = endpoint === 0 ? 0 : Math.min(Number(ra), 359.99999999999994)
  const confidence = Number(input.confidence.value)
  if (!Number.isFinite(confidence)) {
    return { ok: false, path: 'confidence', reason: 'Expected a finite confidence' }
  }

  let radiusArcsec = null
  if (radius !== null) {
    if (radius.unit !== 'arcsec' && radius.unit !== 'arcmin') {
      return { ok: false, path: 'radius.unit', reason: 'Expected arcsec or arcmin' }
    }
    const token = radius.value.value
    radiusArcsec = radius.unit === 'arcmin' ? arcminutesToArcseconds(token) : token
    const projected = Number(radiusArcsec)
    if (!Number.isFinite(projected) || projected <= 0) {
      return {
        ok: false,
        path: 'radius.value',
        reason: 'Expected a finite positive radius in arcseconds',
      }
    }
  }

  return {
    ok: true,
    value: { origin, frame, shape, stationary, raDeg, decDeg: Number(dec), confidence, radiusArcsec },
  }
}

export function decidePosition(position: Localization): Cone | { deferred: true; reason: string } {
  const { origin, frame, shape, stationary, raDeg, decDeg, radiusArcsec } = position
  if (!stationary) return { deferred: true, reason: 'Only stationary targets are supported' }
  if (frame !== 'J2000') return { deferred: true, reason: 'Only the J2000 frame is supported' }
  if (shape !== 'circle') return { deferred: true, reason: 'Only a circle is supported' }
  if (radiusArcsec === null) return { deferred: true, reason: 'The radius is unknown' }
  if (compareNumber(radiusArcsec, '20') > 0) {
    return { deferred: true, reason: 'The radius exceeds 20 arcsec' }
  }
  return { origin, raDeg, decDeg, radiusArcsec: Number(radiusArcsec) }
}
