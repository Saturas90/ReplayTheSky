import { expect, test } from 'vitest'
import { direction, Viewport } from '../../src/web/overview'

test('MAP1 reads RA east-left and Dec north-up from the unrounded chart', () => {
  for (const [x, y, ra, dec] of [
    [360, 180, 180, 0],
    [420.1426, 179.1646, 149.9287, 0.4177],
    [112.52514, 16.44232, 303.73743, 81.77884],
    [719.998, 180, 0.001, 0],
    [0.002, 180, 359.999, 0],
  ]) {
    const d = direction({ x, y })
    expect(d.raDeg).toBeCloseTo(ra, 5)
    expect(d.decDeg).toBeCloseTo(dec, 5)
  }
})

test('the viewport wraps without a seam jump and keeps an off-axis focus while zooming', () => {
  const view = new Viewport()
  const west = view.world(0.999, 0.65)
  view.scale(4, 0.999, 0.65)
  const [point] = view.copies(west, 720, 360)
  expect(point.x).toBeCloseTo(719.28, 6)
  expect(point.y).toBeCloseTo(234, 6)
  view.set(-720, -900, 2)
  expect(view.world(0.5, 0)).toEqual({ x: 0, y: 0 })
  expect(view.copies({ x: 719.998, y: 90 }, 720, 360)[0].x).toBeCloseTo(359.996, 6)
})
