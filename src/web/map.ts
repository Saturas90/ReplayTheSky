import { arcsecond, rad } from '../core/angles'
import type { CaseView, Direction, Observation, Position, Sample, Snapshot } from '../core/view'
import { anchored, clamp, plane, type Camera, type Pixel } from './projection'
import { drawFieldGrid, drawGrid, illustrativeSky } from './sky'
import { btn, esc, get, icon } from './ui'

type Item = {
  key: string
  name: string
  type: Sample['type']
  description: string
  point: Direction
  sample: boolean
}
const types = ['X-ray', 'Gamma-ray', 'Optical'] as const
const symbol = (type: string) => `<i class="symbol ${type.toLowerCase()}"></i>`
const centre = (p: Direction, fov: number) => ({ raDeg: p.raDeg, decDeg: p.decDeg, fov })
const neutral = { raDeg: 180, decDeg: 0, fov: 90 }
export function localFov(position: Position, w: number, h: number) {
  return (Math.atan((2 * Math.tan(position.radiusArcsec * arcsecond) * w) / h) * 2) / rad
}
export class SkyMap {
  private root = get('map')
  private canvas = get<HTMLCanvasElement>('sky')
  private background = illustrativeSky()
  private camera: Camera = { ...neutral }
  private follow = true
  private previous?: { camera: Camera; follow: boolean }
  private skyKey = ''
  private pointsKey = ''
  private frame = 0
  private selected = ''
  private focus?: Direction
  private items: Item[] = []
  private obs?: Observation
  private region?: Position
  private layers = new Set<string>()
  private dragging = false
  private pointers = new Map<number, Pixel>()
  private base?: { camera: Camera; anchor: Direction; distance: number; pointer: Pixel }
  private observer = new ResizeObserver(() => this.schedule())
  private blockedClick = false
  private wheelTimer = 0

  constructor() {
    get('tools').innerHTML =
      `<button class="layer" data-act="layers" aria-expanded="false">${icon('layers', 24)} Layers</button>
   <div class="tower">${btn('plus', 'Zoom in', 'plus')}${btn('minus', 'Zoom out', 'minus')}${btn('recenter', 'Recenter', 'target')}</div>
   <button id="whole" data-act="whole" hidden>${icon('back', 17)} Overview</button>`
    get('layers').innerHTML = ['Illustrative sky', 'Coordinate grid', ...types, 'Sample markers']
      .map((name) => `<label><input type="checkbox" checked value="${name}">${name}</label>`)
      .join('')
    get('layers').addEventListener('change', () => this.syncLayers())
    this.syncLayers()
    this.observer.observe(this.root)
    this.bindGestures()
  }
  reset() {
    this.previous = undefined
    this.follow = true
    this.camera = { ...neutral }
    this.selected = ''
    this.focus = undefined
    get('layers')
      .querySelectorAll('input')
      .forEach((el) => (el.checked = true))
    this.syncLayers()
  }
  private syncLayers() {
    this.layers = new Set(
      [...get('layers').querySelectorAll<HTMLInputElement>('input:checked')].map((e) => e.value),
    )
    get('legend').innerHTML = types
      .filter((t) => this.layers.has(t))
      .map((t) => `<span>${symbol(t)}${t}</span>`)
      .join('')
    this.schedule()
  }
  update(
    snapshot: Snapshot,
    chosen: CaseView | undefined,
    sample: Sample | undefined,
    obs: Observation | undefined,
    select = false,
  ) {
    const key = sample?.id ?? chosen?.name ?? ''
    const changed = key !== this.selected
    const p = sample ?? chosen?.position ?? undefined
    const previousPos = this.region
    this.region = chosen?.position ?? undefined
    this.obs = obs
    this.items = []
    for (const event of snapshot.events) {
      if (event.position)
        this.items.push({
          key: event.name,
          name: event.name,
          description: event.type,
          type: 'X-ray',
          point: event.position,
          sample: false,
        })
    }
    for (const m of snapshot.markers)
      this.items.push({
        key: m.id,
        name: m.id,
        description: 'Simulated marker',
        type: m.type,
        point: m,
        sample: true,
      })
    if (!p && this.previous) this.overview()
    if (changed || select) this.previous = undefined
    if (select) this.follow = true
    if (!p && changed && this.follow) this.camera = { ...neutral }
    if (p && this.follow) {
      if (this.previous && this.region && previousPos?.availableAt !== this.region.availableAt) {
        this.camera = centre(p, this.fieldFov())
      } else this.camera = centre(p, changed || select ? this.bounds(snapshot.fov) : this.camera.fov)
    }
    this.selected = key
    this.focus = p
    this.draw()
  }
  private fieldFov() {
    return this.region ? localFov(this.region, this.root.clientWidth, this.root.clientHeight) : 1
  }
  field() {
    if (!this.region) return
    if (!this.previous) this.previous = { camera: this.camera, follow: this.follow }
    this.follow = true
    this.camera = centre(this.region, this.fieldFov())
    this.schedule()
  }
  overview() {
    if (!this.previous) return
    this.camera = this.previous.camera
    this.follow = this.previous.follow
    this.previous = undefined
    if (this.focus && this.follow) this.camera = centre(this.focus, this.camera.fov)
    this.schedule()
  }
  recenter() {
    this.follow = true
    this.camera = centre(this.focus ?? neutral, this.previous ? this.fieldFov() : this.camera.fov)
    this.schedule()
  }
  keepSelectionVisible() {
    if (!this.focus) return
    const { w, h } = this.size
    const point = plane(this.camera, w, h).project(this.focus)
    if (!point || point.x < 22 || point.x > w - 22 || point.y < 22 || point.y > h - 22) {
      this.camera = centre(this.focus, this.camera.fov)
      this.draw()
    }
  }
  private schedule() {
    if (!this.frame)
      this.frame = requestAnimationFrame(() => {
        this.frame = 0
        this.draw()
      })
  }
  private get size() {
    return { w: this.root.clientWidth, h: this.root.clientHeight }
  }
  private bounds(fov: number) {
    return clamp(fov, this.previous?.camera ? 0.001 : 1.5, this.previous ? 1 : 120)
  }
  zoom(factor: number, p?: Pixel) {
    const { w, h } = this.size
    const camera = { ...this.camera, fov: this.bounds(this.camera.fov * factor) }
    if (p) {
      this.follow = false
      this.camera = anchored(camera, plane(this.camera, w, h).inverse(p), p, w, h)
    } else this.camera = camera
    this.schedule()
  }
  private bindGestures() {
    const el = this.root
    const mouse = (e: MouseEvent) => {
      const r = el.getBoundingClientRect()
      return { x: e.clientX - r.left, y: e.clientY - r.top }
    }
    const gesture = () => {
      const [a, b] = this.pointers.values()
      return b
        ? {
            pointer: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
            distance: Math.max(1, Math.hypot(a.x - b.x, a.y - b.y)),
          }
        : { pointer: a, distance: 1 }
    }
    const begin = () => {
      const { pointer, distance } = gesture(),
        { w, h } = this.size
      this.base = {
        camera: this.camera,
        anchor: plane(this.camera, w, h).inverse(pointer),
        pointer,
        distance,
      }
    }
    el.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || (e.target as Element).closest('#tools,.menu,#catalog')) return
      if (!this.pointers.size) this.blockedClick = false
      this.pointers.set(e.pointerId, mouse(e))
      begin()
      if (!(e.target as Element).closest('button')) el.setPointerCapture(e.pointerId)
    })
    el.addEventListener('pointermove', (e) => {
      if (!this.pointers.has(e.pointerId) || !this.base) return
      this.pointers.set(e.pointerId, mouse(e))
      const { pointer, distance } = gesture(),
        b = this.base
      if (
        !this.dragging &&
        this.pointers.size === 1 &&
        Math.hypot(b.pointer.x - pointer.x, b.pointer.y - pointer.y) < 5
      )
        return
      el.setPointerCapture(e.pointerId)
      this.dragging = true
      this.blockedClick = true
      this.follow = false
      const { w, h } = this.size
      this.camera = anchored(
        { ...b.camera, fov: this.bounds((b.camera.fov * b.distance) / distance) },
        b.anchor,
        pointer,
        w,
        h,
      )
      this.schedule()
    })
    const end = (e: PointerEvent) => {
      if (!this.pointers.delete(e.pointerId)) return
      if (this.pointers.size) begin()
      else {
        this.dragging = false
        this.base = undefined
        this.schedule()
      }
    }
    window.addEventListener('pointerup', end)
    el.addEventListener('pointercancel', end)
    el.addEventListener('lostpointercapture', (e) => {
      if (e.target === el && !el.hasPointerCapture(e.pointerId)) end(e)
    })
    el.addEventListener(
      'click',
      (e) => {
        if (this.blockedClick && e.detail && (e.target as Element).closest('#points'))
          e.stopPropagation()
      },
      true,
    )
    el.addEventListener(
      'wheel',
      (e) => {
        if ((e.target as Element).closest('#catalog,.menu')) return
        e.preventDefault()
        this.zoom(Math.exp(clamp(e.deltaY, -150, 150) * 0.002), mouse(e))
        clearTimeout(this.wheelTimer)
        this.wheelTimer = window.setTimeout(() => {
          this.wheelTimer = 0
          this.schedule()
        }, 130)
      },
      { passive: false },
    )
    el.addEventListener('keydown', (e) => {
      if (e.target !== el) return
      const { w, h } = this.size
      const change: Record<string, number[]> = {
        ArrowLeft: [-1, 0],
        ArrowRight: [1, 0],
        ArrowUp: [0, -1],
        ArrowDown: [0, 1],
      }
      const dir = change[e.key]
      if (dir) {
        this.camera = centre(
          plane(this.camera, w, h).inverse({ x: w / 2 + dir[0] * w * 0.1, y: h / 2 + dir[1] * h * 0.1 }),
          this.camera.fov,
        )
        this.follow = false
        this.schedule()
      } else if (['+', '=', '-'].includes(e.key)) this.zoom(e.key === '-' ? 1.4 : 1 / 1.4)
      else return
      e.preventDefault()
    })
  }
  draw() {
    const { w, h } = this.size
    if (!w || !h) return
    const dpr = window.devicePixelRatio
    const sky = this.layers.has('Illustrative sky') && !this.previous
    const grid = this.layers.has('Coordinate grid')
    const fast = !!(this.dragging || this.wheelTimer)
    const key = JSON.stringify([this.camera, w, h, sky, grid, dpr, fast, !!this.previous])
    const p = plane(this.camera, w, h)
    if (key !== this.skyKey) {
      this.skyKey = key
      const ctx = this.canvas.getContext('2d')!
      this.canvas.width = w * dpr
      this.canvas.height = h * dpr
      ctx.scale(dpr, dpr)
      if (sky) this.background(ctx, p, fast)
      if (grid) {
        if (this.previous) drawFieldGrid(ctx, p, this.camera)
        else drawGrid(ctx, p)
      }
      this.root.classList.toggle('local', !!this.previous)
      get('credit').textContent = this.previous ? 'Position comparison' : sky ? 'Illustrative sky' : ''
      get('whole').hidden = !this.previous
    }
    let html = ''
    const visible = this.items.filter(
      (it) => this.layers.has(it.type) && (!it.sample || this.layers.has('Sample markers')),
    )
    if (this.previous && this.region) {
      const centrePoint = p.project(this.region)
      if (centrePoint && this.layers.has('X-ray')) {
        const radius = p.scale * Math.tan(this.region.radiusArcsec * arcsecond)
        html += `<span class="errorRing" style="left:${centrePoint.x}px;top:${centrePoint.y}px;width:${radius * 2}px;height:${radius * 2}px"></span>`
      }
      const unit =
        [1, 2, 5, 10, 20, 50, 100, 200, 500].find((t) => p.scale * Math.tan(t * arcsecond) >= 38) ?? 500
      html += `<span class="scale" style="width:${p.scale * Math.tan(unit * arcsecond)}px">${unit}″</span>`
      if (this.obs && this.layers.has('Optical')) {
        const v = p.project(this.obs)
        if (v)
          html += `<button class="marker fieldObs" data-act="evidence" style="left:${v.x}px;top:${v.y}px" aria-label="Inspect ${esc(this.obs.objectId)}">${symbol('Optical')}</button>`
      }
    }
    for (const it of visible) {
      const v = p.project(it.point)
      if (!v || v.x < 0 || v.x > w || v.y < 0 || v.y > h) continue
      const selected = it.key === this.selected
      const labelWidth = w < 510 ? 132 : 166
      const near = visible.filter((other) => other !== it).map((other) => p.project(other.point))
      const offsets = [
        [w < 510 ? 34 : 70, w < 510 ? -137 : -110],
        [55, -155],
        [45, 65],
        [-labelWidth - 48, -96],
        [-labelWidth - 40, 60],
      ]
      const candidates = offsets.map(([x, y]) => ({
        x: clamp(v.x + x, 10, w - labelWidth - 5),
        y: clamp(v.y + y, 16, h - 100),
      }))
      const box =
        candidates.find(
          (b) =>
            !(b.x < 90 && b.y < 230) &&
            ![v, ...near].some(
              (pt) =>
                pt &&
                pt.x > b.x - 18 &&
                pt.x < b.x + labelWidth + 14 &&
                pt.y > b.y - 15 &&
                pt.y < b.y + 65,
            ),
        ) ?? candidates[0]
      const dx = box.x - v.x
      const dy = box.y - v.y
      const X = dx + (dx < 0 ? Math.min(-dx, labelWidth - 38) : 0),
        Y = dy + 29
      const label =
        selected && !this.previous
          ? `<svg class="leader" width="1" height="1" aria-hidden="true"><path d="M ${X * 0.17} ${Y * 0.17} L ${X} ${Y}" stroke="currentColor"/></svg><span class="tag" style="transform:translate(${dx}px,${dy}px)"><b>${esc(it.name)}</b>${esc(it.description)}</span>`
          : ''
      html += `<button class="marker ${selected ? 'active' : ''}" aria-label="${esc(it.name + ' · ' + it.description)}" data-${it.sample ? 'sample' : 'event'}="${esc(it.key)}" style="left:${v.x}px;top:${v.y}px">${selected ? '<span class="cross"></span>' : symbol(it.type)}${label}</button>`
    }
    if (this.pointsKey !== html) {
      get('points').innerHTML = html
      this.pointsKey = html
    }
  }
}
