import { rad } from '../core/angles'
import type { Direction, SkyVector } from '../core/view'

export type Camera = Direction & { fov: number }
export interface Pixel {
  x: number
  y: number
}
export const clamp = (n: number, min: number, max: number) => Math.max(min, Math.min(max, n))
export const wrap = (angle: number) => ((angle % 360) + 360) % 360

// Earth-facing tangent plane. The front hemisphere has positive depth.
export function plane(view: Camera, w: number, h: number) {
  const pole = Math.abs(view.decDeg) === 90
  const ra = pole ? 0 : view.raDeg
  const a = ra * rad,
    b = view.decDeg * rad
  const ca = Math.cos(a),
    sa = Math.sin(a),
    cb = pole ? 0 : Math.cos(b),
    sb = Math.sin(b)
  const scale = w / 2 / Math.tan((view.fov * rad) / 2)
  function project({ raDeg, decDeg }: Direction) {
    const d = raDeg * rad - a,
      t = decDeg * rad
    const cosine = Math.abs(decDeg) === 90 ? 0 : Math.cos(t)
    const p = cosine * Math.cos(d),
      q = Math.sin(t)
    const depth = cb * p + sb * q
    if (depth <= 0) return null
    return {
      x: w / 2 - (cosine * Math.sin(d) * scale) / depth,
      y: h / 2 - ((cb * q - sb * p) * scale) / depth,
    }
  }
  function inverse({ x, y }: Pixel) {
    const east = (w / 2 - x) / scale,
      north = (h / 2 - y) / scale
    const u = cb - north * sb
    return {
      raDeg: u === 0 && east === 0 ? 0 : wrap(ra + Math.atan2(east, u) / rad),
      decDeg: Math.atan2(sb + north * cb, Math.hypot(u, east)) / rad,
    }
  }
  // Keep the denominator for clipping and rational Bézier subdivision.
  function homogeneous([x, y, z]: SkyVector): SkyVector {
    const forward = ca * x + sa * y
    return [scale * (sa * x - ca * y), scale * (sb * forward - cb * z), cb * forward + sb * z]
  }
  return { project, inverse, homogeneous, scale, ca, sa, cb, sb, w, h }
}
export type Plane = ReturnType<typeof plane>

// Solve the inverse projection at the pointer for the new camera centre.
export function anchored(camera: Camera, anchor: Direction, p: Pixel, w: number, h: number): Camera {
  const scale = plane(camera, w, h).scale
  const east = (w / 2 - p.x) / scale,
    north = (h / 2 - p.y) / scale
  const sin = (Math.sin(anchor.decDeg * rad) * Math.hypot(1, east, north)) / Math.hypot(1, north)
  // Past a pole two north-up views can put the same direction at this pixel.
  // Compare both rotations, including longitude across the 0° seam.
  const angle = Math.asin(clamp(sin, -1, 1))
  const tilt = Math.atan(north)
  const primary = angle - tilt
  const alternate = (angle < 0 ? -Math.PI : Math.PI) - angle - tilt
  const solve = (dec: number) => {
    const offset = Math.atan2(east, Math.cos(dec) - north * Math.sin(dec))
    return { raDeg: wrap(anchor.raDeg - offset / rad), decDeg: dec / rad, fov: camera.fov }
  }
  const limit = Math.PI / 2
  const first = solve(clamp(primary, -limit, limit))
  if (Math.abs(alternate) > limit) return first
  const second = solve(alternate)
  const distance = (view: Camera) =>
    Math.hypot(wrap(view.raDeg - camera.raDeg + 180) - 180, view.decDeg - camera.decDeg)
  return Math.abs(primary) > limit || distance(second) < distance(first) ? second : first
}
