import { rad } from '../core/angles'
import type { Direction } from '../core/view'
import { clamp, type Plane } from './projection'

// A reproducible illustrative layer in equatorial coordinates, with no object identities.
function seed() {
  let x = 0x9c5eb094
  return () => {
    x ^= x << 13
    x ^= x >>> 17
    x ^= x << 5
    return (x >>> 0) / 4294967296
  }
}

const size = 2048
function makeDust() {
  const random = seed()
  const lattice = Float32Array.from({ length: 65536 }, random)
  function noise(x: number, y: number) {
    const i = Math.floor(x),
      j = Math.floor(y),
      u = x - i,
      v = y - j
    const p = u * u * (3 - 2 * u),
      q = v * v * (3 - 2 * v)
    const row = (n: number) =>
      lattice[((n & 255) << 8) + (i & 255)] * (1 - p) + lattice[((n & 255) << 8) + ((i + 1) & 255)] * p
    return row(j) * (1 - q) + row(j + 1) * q
  }
  const dust = new Uint8ClampedArray(((size * size) / 2) * 3)
  for (let y = 0; y < size / 2; y++)
    for (let x = 0; x < size; x++) {
      const k = (y * size + x) * 3,
        ra = (x * 360) / size,
        dec = 90 - (y * 360) / size
      const lat = dec - 6 + 31 * Math.sin((ra - 150) * rad)
      const u = (x / size) * 32,
        v = (y / size) * 32
      const s = noise(u + 11, v + 6) - 0.5
      const offset = lat + 6 * s
      const cloud =
        noise(u * 2, v * 2) +
        0.55 * noise(u * 4, v * 4) +
        0.39 * noise(u * 8, v * 8) +
        0.3 * noise(u * 16, v * 16) +
        0.24 * noise(u * 32, v * 32) -
        1.21
      const mist = Math.exp(-0.0027 * lat * lat) * Math.max(0, 0.32 + cloud)
      const filament = Math.exp(-0.015 * offset * offset) * Math.max(0, 0.52 + cloud * 1.35 + s * 0.38)
      const ridge = Math.exp(-0.09 * (offset - 1) ** 2) * Math.max(0, 0.46 + cloud)
      const lane = 1 - 0.89 * Math.exp(-0.2 * (offset + 1 + 3 * cloud) ** 2)
      const grain = 0.81 + random() * 0.37
      const fog = (mist * 15 + filament * 32) * lane * grain
      const light = ridge * grain * lane * 46
      const base = (random() - 0.5) * 5 + 3 * s
      dust[k] = 7 + base + fog * 0.68 + light
      dust[k + 1] = 9 + base + fog * 0.81 + light * 0.64
      dust[k + 2] = 20 + base + fog * 1.72 + light * 0.74
    }
  return dust
}

function catalog() {
  const random = seed(),
    stars = new Float32Array(170000 * 5)
  for (let i = 0; i < stars.length; i += 5) {
    const a = random() * 2 * Math.PI
    const z = random() * 2 - 1,
      r = Math.sqrt(1 - z * z)
    stars[i] = Math.cos(a) * r
    stars[i + 1] = Math.sin(a) * r
    stars[i + 2] = z
    stars[i + 3] = random() ** 5
    stars[i + 4] = random()
  }
  return stars
}
const palette = ['#a5baff', '#c0d0ff', '#ffe2d2', '#ffbc8f', '#f3f5ff']
export function illustrativeSky() {
  const dust = makeDust(),
    stars = catalog(),
    scratch = document.createElement('canvas')
  const brush = scratch.getContext('2d')
  return function drawSky(ctx: CanvasRenderingContext2D, p: Plane, fast: boolean) {
    if (!brush) return
    const { w, h, scale, ca, sa, cb, sb } = p
    const density = fast ? 0.4 : Math.min(1.3, devicePixelRatio)
    const W = (scratch.width = Math.max(1, Math.floor(w * density))),
      H = (scratch.height = Math.max(1, Math.floor(h * density)))
    const data = brush.createImageData(W, H)
    // Interpolate unit-sphere texture coordinates over short scanline spans.
    const a = Math.atan2(sa, ca)
    for (let y = 0; y < H; y++) {
      const north = (h / 2 - y / density) / scale,
        u = cb - north * sb,
        z = sb + north * cb
      let tx = 0,
        ty = 0
      for (let x = 0; x < W + 12; x += 12) {
        const east = (w / 2 - x / density) / scale
        const nx = ((a + Math.atan2(east, u)) * size) / (2 * Math.PI)
        const ny = size / 4 - (Math.atan2(z, Math.hypot(east, u)) * size) / (2 * Math.PI)
        if (x) {
          let dx = nx - tx
          if (Math.abs(dx) > size / 2) dx -= Math.sign(dx) * size
          for (let j = 0; j < 12 && x + j - 12 < W; j++) {
            const xx = tx + (j * dx) / 12,
              yy = ty + (j * (ny - ty)) / 12
            const X = Math.floor(xx) & (size - 1),
              Y = clamp(Math.floor(yy), 0, size / 2 - 2)
            const k = (Y * size + X) * 3,
              o = (y * W + x - 12 + j) * 4
            const f = xx - Math.floor(xx),
              g = yy - Y
            const next = X === size - 1 ? k - 3 * (size - 1) : k + 3
            const grain =
              Math.sin(Math.floor(xx * 5) * 12.9898 + Math.floor(yy * 5) * 78.233) * 43758.5453
            const sparkle = 0.68 + (grain - Math.floor(grain)) * 0.64
            for (let b = 0; b < 3; b++) {
              const off = size * 3 + b
              data.data[o + b] =
                ((dust[k + b] * (1 - f) + dust[next + b] * f) * (1 - g) +
                  (dust[k + off] * (1 - f) + dust[next + off] * f) * g) *
                sparkle
            }
            data.data[o + 3] = 255
          }
        }
        tx = nx
        ty = ny
      }
    }
    brush.putImageData(data, 0, 0)
    ctx.drawImage(scratch, 0, 0, w, h)
    for (let i = 0; i < stars.length; i += 5) {
      const X = stars[i],
        Y = stars[i + 1],
        Z = stars[i + 2]
      const u = ca * X + sa * Y,
        d = cb * u + sb * Z
      if (d <= 0) continue
      const x = w / 2 + (scale * (sa * X - ca * Y)) / d,
        y = h / 2 + (scale * (sb * u - cb * Z)) / d
      if (x < -10 || y < -10 || x > w + 10 || y > h + 10) continue
      const l = stars[i + 3],
        color = palette[Math.floor(stars[i + 4] * palette.length)]
      const r = (0.42 + l * 0.59) * clamp(Math.sqrt(scale / 550), 0.66, 1.08)
      if (w < 670 && i % 3 !== 0) continue
      if (l > 0.985) {
        const radius = (3 + (8 * (l - 0.985)) / 0.015) * r
        const g = ctx.createRadialGradient(x, y, 0, x, y, radius)
        g.addColorStop(0, color)
        g.addColorStop(0.19, color + '4c')
        g.addColorStop(1, color + '00')
        ctx.globalAlpha = 0.57
        ctx.fillStyle = g
        ctx.fillRect(x - radius, y - radius, 2 * radius, 2 * radius)
        if (l > 0.997) {
          ctx.fillStyle = color
          ctx.globalAlpha = 0.6
          ctx.fillRect(x - 0.36, y - 6, 0.72, 12)
          ctx.fillRect(x - 6, y - 0.36, 12, 0.72)
        }
      }
      ctx.fillStyle = l > 0.93 ? '#fff' : color
      ctx.globalAlpha = 0.31 + l * 0.67
      ctx.beginPath()
      ctx.arc(x, y, r, 0, Math.PI * 2)
      ctx.fill()
    }
    ctx.globalAlpha = 1
  }
}

// The local graticule uses equatorial multiples independent of camera position.
export function drawFieldGrid(ctx: CanvasRenderingContext2D, p: Plane, center: Direction) {
  const radius = Math.atan(Math.hypot(p.w, p.h) / (2 * p.scale)) / rad
  const lo = Math.max(-90, center.decDeg - radius)
  const hi = Math.min(90, center.decDeg + radius)
  const extent =
    Math.abs(center.decDeg) + radius >= 90 ? 180 : Math.asin(Math.sin(radius * rad) / p.cb) / rad
  const step = (degrees: number) => {
    const base = 10 ** Math.floor(Math.log10(degrees * 3600))
    const multiple = [1, 2, 5, 10].find((n) => n * base >= degrees * 3600) ?? 10
    return (multiple * base) / 3600
  }
  const spacing = 38 / (p.scale * rad)
  const raStep = Math.min(30, step(spacing / Math.max(p.cb, Math.sin(radius * rad))))
  const decStep = step(spacing)
  const left = center.raDeg - extent
  const right = center.raDeg + extent
  ctx.beginPath()
  const point = (raDeg: number, decDeg: number, start: boolean) => {
    const pos = p.project({ raDeg, decDeg })
    if (!pos) return
    if (start) ctx.moveTo(pos.x, pos.y)
    else ctx.lineTo(pos.x, pos.y)
  }
  // Meridians are straight in a tangent plane. Parallels curve near a pole.
  for (let i = Math.ceil(left / raStep); i * raStep <= right; i++) {
    point(i * raStep, lo, true)
    point(i * raStep, hi, false)
  }
  const segments = Math.max(2, Math.ceil(extent))
  for (let i = Math.ceil(lo / decStep); i * decStep <= hi; i++) {
    for (let j = 0; j <= segments; j++) point(left + (2 * extent * j) / segments, i * decStep, j === 0)
  }
  ctx.strokeStyle = '#92b8dc30'
  ctx.stroke()
}

export function drawGrid(ctx: CanvasRenderingContext2D, p: Plane) {
  const { w, h, scale } = p
  const fov = (2 * Math.atan(w / 2 / scale)) / rad
  const step = fov > 60 ? 15 : fov > 22 ? 5 : fov > 8 ? 2 : fov > 4 ? 1 : 0.5
  const dStep = fov > 60 ? 10 : step
  ctx.lineWidth = 0.85
  ctx.strokeStyle = 'rgba(167,189,238,.32)'
  ctx.fillStyle = '#d5d9ec'
  ctx.font = (w < 650 ? '11' : '14') + 'px Inter, sans-serif'
  ctx.textBaseline = 'middle'
  function trace(ra: number, dec: number, da: number, dd: number, n: number) {
    ctx.beginPath()
    let moving = false
    for (let i = 0; i <= n; i++) {
      const point = p.project({ raDeg: ra + da * i, decDeg: dec + dd * i })
      if (!point || Math.abs(point.x) > w * 3 || Math.abs(point.y) > h * 3) {
        moving = false
        continue
      }
      if (moving) ctx.lineTo(point.x, point.y)
      else ctx.moveTo(point.x, point.y)
      moving = true
    }
    ctx.stroke()
  }
  for (let a = 0; a < 360; a += step) trace(a, -90, 0, 1, 180)
  for (let b = -90 + dStep; b < 90; b += dStep) trace(0, b, 1, 0, 360)
  ctx.shadowColor = '#080a15'
  ctx.shadowBlur = 5
  for (const y of [14, h - 14]) {
    let last = 36
    ctx.textAlign = 'center'
    for (let x = 2; x < w - 36; x += 2) {
      const a = p.inverse({ x, y }).raDeg,
        prev = p.inverse({ x: x - 2, y }).raDeg
      if (Math.floor(a / step) === Math.floor(prev / step) || x < last + 59) continue
      const v = (Math.round(a / step) * step) % 360
      const hours = Math.floor(v / 15),
        m = Math.round((v % 15) * 4)
      if (y > h / 2 && x < (w < 600 ? 350 : 320)) continue
      ctx.fillText(hours + 'ʰ' + (m ? m + 'ᵐ' : ''), x, y)
      last = x
    }
  }
  for (const x of [9, w - 9]) {
    let last = 0
    ctx.textAlign = x === 9 ? 'left' : 'right'
    for (let y = 2; y < h - 45; y += 2) {
      const b = p.inverse({ x, y }).decDeg,
        prev = p.inverse({ x, y: y - 2 }).decDeg
      if (
        Math.floor(b / dStep) === Math.floor(prev / dStep) ||
        y < last + 54 ||
        (x === 9 && w < 1180 && y < 230)
      )
        continue
      const D = Math.round(b / dStep) * dStep
      ctx.fillText((D > 0 ? '+' : '') + D + '°', x, y)
      last = y
    }
  }
  ctx.shadowBlur = 0
}
