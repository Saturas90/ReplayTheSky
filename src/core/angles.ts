import type { Direction } from './view'

export const rad = Math.PI / 180
export const arcsecond = rad / 3600

export function separation(a: Direction, b: Direction) {
  // Every meridian meets at a pole. Avoid the residual from cos(π/2).
  if (Math.abs(a.decDeg) === 90 || Math.abs(b.decDeg) === 90) {
    return Math.abs(a.decDeg - b.decDeg) * 3600
  }
  const d = (b.raDeg - a.raDeg) * rad
  const p = a.decDeg * rad,
    q = b.decDeg * rad
  const x = Math.cos(q) * Math.sin(d)
  const y = Math.cos(p) * Math.sin(q) - Math.sin(p) * Math.cos(q) * Math.cos(d)
  const dot = Math.sin(p) * Math.sin(q) + Math.cos(p) * Math.cos(q) * Math.cos(d)
  return Math.atan2(Math.hypot(x, y), dot) / arcsecond
}
