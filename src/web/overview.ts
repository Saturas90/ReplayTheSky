import type { CaseView, SkyLocation } from '../core/view'
import { clamp, wrap, type Pixel } from './projection'

export type Target = { event: CaseView; position: SkyLocation }
export const locationId = (p: SkyLocation) => p.circularId + '/' + p.ordinal

// Rust supplies chart coordinates, x increasing westward across 720 units.
export function direction(p: Pixel) {
  return { raDeg: wrap(360 - p.x / 2), decDeg: clamp(90 - p.y / 2, -90, 90) }
}
const mod = (x: number) => ((x % 720) + 720) % 720
export class Viewport {
  x = 360
  y = 180
  zoom = 1

  set(x = 360, y = 180, zoom = 1) {
    this.zoom = clamp(zoom, 1, 128)
    this.x = mod(x)
    this.y = clamp(y, 180 / this.zoom, 360 - 180 / this.zoom)
  }
  world(x: number, y: number) {
    return { x: mod(this.x + ((x - 0.5) * 720) / this.zoom), y: this.y + ((y - 0.5) * 360) / this.zoom }
  }
  scale(factor: number, x = 0.5, y = 0.5) {
    const anchor = this.world(x, y)
    const zoom = clamp(this.zoom * factor, 1, 128)
    this.set(anchor.x - ((x - 0.5) * 720) / zoom, anchor.y - ((y - 0.5) * 360) / zoom, zoom)
  }
  // At the seam both edges can be visible. Only one copy enters the tab order.
  copies(world: Pixel, w: number, h: number, pad = 0): Pixel[] {
    const y = h * (0.5 + ((world.y - this.y) * this.zoom) / 360)
    if (y < -pad || y > h + pad) return []
    const x = w * (0.5 + ((mod(world.x - this.x + 360) - 360) * this.zoom) / 720)
    return [x, x + w * this.zoom, x - w * this.zoom]
      .filter((v) => v >= -pad && v <= w + pad)
      .map((x) => ({ x, y }))
  }
}

export function groups(targets: Target[], view: Viewport, w: number, h: number) {
  // Cluster distinct identities before expanding edge copies. Join connected
  // components so even chains of overlapping 44 px targets remain selectable.
  const visible = targets.filter((t) => view.copies(t.position.overview, w, h, 22).length)
  const overlap = (a: Target, b: Target) => {
    const p = a.position.overview,
      q = b.position.overview
    const dx = Math.abs(p.x - q.x)
    return (
      (Math.min(dx, 720 - dx) * w * view.zoom) / 720 < 44 &&
      (Math.abs(p.y - q.y) * h * view.zoom) / 360 < 44
    )
  }
  const result: Target[][] = []
  for (const target of visible) {
    const group = [target]
    for (let i = result.length - 1; i >= 0; i--) {
      if (result[i].some((other) => overlap(target, other))) {
        group.push(...result.splice(i, 1)[0])
      }
    }
    result.push(group)
  }
  return result
}
