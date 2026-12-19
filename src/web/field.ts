import type { SkyVector, SmallCircle } from '../core/view'
import type { Pixel, Plane } from './projection'

const mix = (a: SkyVector, b: SkyVector): SkyVector => [
  (a[0] + b[0]) / 2,
  (a[1] + b[1]) / 2,
  (a[2] + b[2]) / 2,
]

function distanceToChord(p: Pixel, a: Pixel, b: Pixel) {
  const dx = b.x - a.x
  const dy = b.y - a.y
  const squared = dx * dx + dy * dy
  const t = squared > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / squared)) : 0
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy)
}

export function circlePath(circle: SmallCircle, p: Plane) {
  const { w, h } = p
  const [base, east, north] = [circle.base, circle.east, circle.north].map(p.homogeneous)
  const pixel = ([x, y, z]: SkyVector) => ({ x: w / 2 + x / z, y: h / 2 + y / z })
  const controls = (angle: number, weight: number): SkyVector => {
    const c = Math.cos(angle)
    const s = Math.sin(angle)
    return [
      weight * base[0] + c * east[0] + s * north[0],
      weight * base[1] + c * east[1] + s * north[1],
      weight * base[2] + c * east[2] + s * north[2],
    ]
  }
  let d = ''
  let last: SkyVector | undefined
  function trace(a: SkyVector, b: SkyVector, c: SkyVector, depth: number) {
    const points = [a, b, c]
    // Clip against the view frustum before dividing by depth. The margin keeps strokes at its edge.
    const width = w / 2 + 2
    const height = h / 2 + 2
    if (
      points.every(([, , z]) => z <= 0) ||
      points.every(([x, , z]) => x > width * z) ||
      points.every(([x, , z]) => -x > width * z) ||
      points.every(([, y, z]) => y > height * z) ||
      points.every(([, y, z]) => -y > height * z)
    )
      return
    if (points.every(([, , z]) => z > 0)) {
      const start = pixel(a)
      const end = pixel(c)
      // With positive projected weights the curve lies inside the control triangle.
      if (distanceToChord(pixel(b), start, end) < 0.49) {
        if (last !== a) d += `M${start.x} ${start.y}`
        d += `L${end.x} ${end.y}`
        last = c
        return
      }
    }
    if (depth >= 40) return
    const ab = mix(a, b)
    const bc = mix(b, c)
    const mid = mix(ab, bc)
    trace(a, ab, mid, depth + 1)
    trace(mid, bc, c, depth + 1)
  }
  // Four exact rational quadratics represent the spherical small circle.
  const quarter = Math.PI / 2
  let start = controls(0, 1)
  for (let i = 0; i < 4; i++) {
    const end = controls((i + 1) * quarter, 1)
    trace(start, controls((i + 0.5) * quarter, Math.SQRT1_2), end, 0)
    start = end
  }
  return d
}
