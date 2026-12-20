import { atlasLayerButton } from './atlas'
import { arcsecond, rad, separation } from '../core/angles'
import type {
  CaseView,
  Direction,
  FieldLayer,
  Observation,
  Position,
  Sample,
  SkyLocation,
  Snapshot,
} from '../core/view'
import { circlePath } from './field'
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
const centre = (p: Direction, fov: number) => ({
  raDeg: Math.abs(p.decDeg) === 90 ? 0 : p.raDeg,
  decDeg: p.decDeg,
  fov,
})
const neutral = { raDeg: 180, decDeg: 0, fov: 90 }
const angularUnits = { arcseconds: [1, '″'], arcminutes: [60, '′'], degrees: [3600, '°'] } as const
const fieldLabel = (p: FieldLayer) =>
  `${p.instrument} · GCN ${p.circularId}${p.refines ? ' · Refinement' : ''} · #${p.ordinal}`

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
  private region?: Position | SkyLocation
  private fieldLayers: FieldLayer[] = []
  private fieldCandidates: Observation[] = []
  private compared = new Set<string>()
  private fieldControlKey = ''
  private lastCutoff?: number
  private lastExposure?: number
  private scaleArcsec = 10
  private units: keyof typeof angularUnits = 'arcseconds'
  private layers = new Set<string>()
  private dragging = false
  private pointers = new Map<number, Pixel>()
  private base?: { camera: Camera; anchor: Direction; distance: number; pointer: Pixel }
  private observer = new ResizeObserver(() => this.schedule())
  private blockedClick = false
  private wheelTimer = 0

  constructor(private changed: () => void) {
    get('tools').innerHTML =
      atlasLayerButton +
      `<button class="layer" data-act="layers" aria-expanded="false">${icon('layers', 24)} Layers</button>
   <div class="tower">${btn('plus', 'Zoom in', 'plus')}${btn('minus', 'Zoom out', 'minus')}${btn('recenter', 'Recenter', 'target')}</div>
   <button id="whole" data-act="whole" hidden>${icon('back', 17)} Overview</button>
   <details id="fieldControls" hidden><summary>Compare positions</summary><div id="fieldOptions"></div></details>`
    get('fieldControls').addEventListener('change', (event) => {
      const el = event.target as HTMLInputElement
      if (el.name === 'angleUnit') {
        this.units = el.value as keyof typeof angularUnits
        this.draw()
        get('fieldOptions').querySelector('select')?.focus()
      } else if (el.name === 'fieldLayer') {
        if (el.checked) this.compared.add(el.value)
        else this.compared.delete(el.value)
      }
      this.schedule()
      this.changed()
    })
    get('layers').innerHTML = ['Illustrative sky', 'Coordinate grid', ...types, 'Sample markers']
      .map((name) => `<label><input type="checkbox" checked value="${name}">${name}</label>`)
      .join('')
    get('layers').addEventListener('change', () => {
      this.syncLayers()
      this.changed()
    })
    this.syncLayers()
    // Canvas keeps the fallback glyphs if the first grid precedes the webfont.
    document.fonts.addEventListener('loadingdone', () => {
      this.skyKey = ''
      this.draw()
    })
    this.observer.observe(this.root)
    this.bindGestures()
  }
  reset() {
    this.cancelGestures()
    this.previous = undefined
    this.follow = true
    this.camera = { ...neutral }
    this.selected = ''
    this.lastCutoff = this.lastExposure = undefined
    this.focus = undefined
    this.clearComparison()
    this.units = 'arcseconds'
    get('layers')
      .querySelectorAll('input')
      .forEach((el) => (el.checked = true))
    this.syncLayers()
  }
  save(params: URLSearchParams) {
    for (const input of get('layers').querySelectorAll('input'))
      if (!input.checked) params.append('hide', input.value)
    if (this.previous) {
      params.set('field', '1')
      params.set('units', this.units)
      params.set('scale', String(this.scaleArcsec))
      for (const key of this.compared) params.append('compare', key)
    }
    if (this.previous || !this.follow || this.camera.fov !== neutral.fov) {
      params.set('fov', String(this.camera.fov))
      if (!this.follow) {
        params.set('ra', String(this.camera.raDeg))
        params.set('dec', String(this.camera.decDeg))
      }
    }
  }
  restore(params: URLSearchParams) {
    const hidden = params.getAll('hide')
    for (const input of get('layers').querySelectorAll('input'))
      input.checked = !hidden.includes(input.value)
    this.syncLayers()
    if (params.get('field') === '1' && this.region) {
      this.field()
      if (!this.previous) return
      const units = params.get('units')
      if (units && Object.hasOwn(angularUnits, units)) this.units = units as keyof typeof angularUnits
      const scale = Number(params.get('scale'))
      if (scale >= 1 && scale <= 500) this.scaleArcsec = scale
      for (const key of params.getAll('compare')) {
        if (key !== this.region.fieldId && this.fieldLayers.some((p) => p.fieldId === key))
          this.compared.add(key)
      }
    }
    const fov = Number(params.get('fov'))
    if (Number.isFinite(fov) && fov === this.bounds(fov)) {
      this.camera = { ...this.camera, fov }
      const raDeg = Number(params.get('ra')),
        decDeg = Number(params.get('dec'))
      if (
        params.has('ra') &&
        params.has('dec') &&
        raDeg >= 0 &&
        raDeg <= 360 &&
        Math.abs(decDeg) <= 90
      ) {
        this.follow = false
        this.camera = { raDeg, decDeg, fov }
      }
    }
    this.draw()
  }
  private syncLayers() {
    this.layers = new Set(
      [...get('layers').querySelectorAll<HTMLInputElement>('input:checked')].map((e) => e.value),
    )
    this.schedule()
  }
  private cancelGestures() {
    if (this.pointers.size) this.blockedClick = true
    for (const id of this.pointers.keys()) {
      if (this.root.hasPointerCapture(id)) this.root.releasePointerCapture(id)
    }
    this.pointers.clear()
    this.base = undefined
    this.dragging = false
    clearTimeout(this.wheelTimer)
    this.wheelTimer = 0
  }
  private clearComparison() {
    this.compared.clear()
    get<HTMLDetailsElement>('fieldControls').open = false
    get('fieldOptions').replaceChildren()
    this.fieldControlKey = ''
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
    const region = chosen?.position ?? chosen?.point
    const p = sample ?? region ?? undefined
    get('atlasButton').hidden = false
    const previousPos = this.region
    this.region = region ?? undefined
    this.fieldLayers = chosen?.fieldLayers ?? []
    this.fieldCandidates = chosen?.detections ?? []
    this.obs = obs
    const rewound =
      (this.lastCutoff !== undefined && snapshot.at < this.lastCutoff) ||
      (snapshot.observed !== undefined &&
        this.lastCutoff !== undefined &&
        snapshot.observed < (this.lastExposure ?? this.lastCutoff))
    if (snapshot.at !== this.lastCutoff || this.lastExposure !== snapshot.observed) this.cancelGestures()
    const newRegion = this.region && this.region.fieldId !== previousPos?.fieldId
    this.lastCutoff = snapshot.at
    this.lastExposure = snapshot.observed
    if (changed || select || rewound || newRegion) this.clearComparison()
    this.items = []
    for (const event of snapshot.events) {
      const point = event.name === chosen?.name ? region : event.position
      if (point)
        this.items.push({
          key: event.name,
          name: event.name,
          description: event.type,
          type: 'X-ray',
          point,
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
    this.focus = p
    if (rewound) {
      this.follow = true
      this.camera = p ? centre(p, clamp(snapshot.fov, 1.5, 120)) : { ...neutral }
      if (changed || !p) this.previous = undefined
      else if (this.previous) this.previous = { camera: this.camera, follow: true }
    }
    if (!p && this.previous) this.overview()
    if (changed || select) this.previous = undefined
    if (select) this.follow = true
    if (!p && changed && this.follow) this.camera = { ...neutral }
    if (this.previous && this.region && (newRegion || rewound)) this.fitField()
    else if (p && this.follow)
      this.camera = centre(p, changed || select ? this.bounds(snapshot.fov) : this.camera.fov)
    this.selected = key
    this.draw()
  }
  fitField(includeComparison = false) {
    if (!this.region || !this.previous) return
    const p = this.region
    const { w, h } = this.size
    // A hidden map has no scale. Keep the newly centred overview until
    // the user can open a field at a measurable size.
    if (!w || !h) return this.overview()
    const candidates = this.visibleCandidates.map((point) => separation(p, point))
    const layers = includeComparison ? this.visibleComparisons : []
    const extent = Math.max(
      this.layers.has('X-ray') ? (p.radiusArcsec ?? 10) : 10,
      ...candidates,
      ...layers.map((layer) => separation(p, layer) + (layer.radiusArcsec ?? 0)),
    )
    const fov =
      Math.max(
        60 * arcsecond,
        2 * Math.atan((1.45 * Math.tan(Math.min(extent, 1800) * arcsecond) * w) / h),
      ) / rad
    if (extent > 1800 || fov > 1) {
      this.overview()
      get('announcer').textContent = 'Positions are too widely separated for the local field.'
      return
    }
    this.follow = true
    this.camera = centre(p, fov)
    const scale = plane(this.camera, w, h).scale
    this.scaleArcsec =
      [1, 2, 5, 10, 20, 50, 100, 200, 500].find(
        (unit) => scale * Math.tan(unit * arcsecond) >= Math.min(w * 0.1, 45),
      ) ?? 500
    this.schedule()
  }
  private get visibleCandidates() {
    return this.layers.has('Optical') ? this.fieldCandidates : []
  }
  private get visibleComparisons() {
    return this.layers.has('X-ray')
      ? this.fieldLayers.filter((item) => this.compared.has(item.fieldId))
      : []
  }
  field() {
    if (!this.region) return
    if (!this.previous) this.previous = { camera: this.camera, follow: this.follow }
    this.fitField()
  }
  overview() {
    if (!this.previous) return
    this.camera = this.previous.camera
    this.follow = this.previous.follow
    this.previous = undefined
    this.clearComparison()
    if (this.focus && this.follow) this.camera = centre(this.focus, this.camera.fov)
    this.schedule()
  }
  recenter() {
    this.follow = true
    if (this.previous) this.fitField()
    else this.camera = centre(this.focus ?? neutral, this.camera.fov)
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
    const fov = this.previous
      ? (2 * Math.atan(Math.tan((this.camera.fov * rad) / 2) * factor)) / rad
      : this.camera.fov * factor
    if (fov > 1 && this.previous) return this.overview()
    const camera = { ...this.camera, fov: this.bounds(fov) }
    if (p) {
      this.follow = false
      this.camera = anchored(camera, plane(this.camera, w, h).inverse(p), p, w, h)
    } else this.camera = camera
    this.schedule()
  }
  stepZoom(out: boolean) {
    const factor = this.previous ? 2 : 1.45
    this.zoom(out ? factor : 1 / factor)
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
      if (e.button !== 0 || (e.target as Element).closest('#tools,.menu,#catalog,#atlas')) return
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
        if (this.blockedClick) this.changed()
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
        if ((e.target as Element).closest('#catalog,.menu,#atlas,#fieldControls')) return
        e.preventDefault()
        this.zoom(Math.exp(clamp(e.deltaY, -150, 150) * 0.002), mouse(e))
        clearTimeout(this.wheelTimer)
        this.wheelTimer = window.setTimeout(() => {
          this.wheelTimer = 0
          this.schedule()
          this.changed()
        }, 130)
      },
      { passive: false },
    )
    el.addEventListener('keydown', (e) => {
      if (e.target !== el || el.classList.contains('allSky')) return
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
      } else if (['+', '=', '-'].includes(e.key)) {
        const factor = this.previous ? 2 : 1.4
        this.zoom(e.key === '-' ? factor : 1 / factor)
      } else return
      this.changed()
      e.preventDefault()
    })
  }
  private fieldOverlay(p: ReturnType<typeof plane>) {
    const region = this.region!
    const id = region.fieldId
    const options = this.fieldLayers.filter((item) => item.fieldId !== id)
    const key = JSON.stringify([id, options, this.units])
    if (key !== this.fieldControlKey) {
      this.fieldControlKey = key
      get('fieldOptions').innerHTML = `<label class="fieldUnits">Angular units
        <select name="angleUnit">${Object.keys(angularUnits)
          .map(
            (unit) =>
              `<option value="${unit}" ${unit === this.units ? 'selected' : ''}>${unit}</option>`,
          )
          .join('')}</select></label>
        ${options
          .map((item) => {
            const value = item.fieldId
            const radius = item.radiusArcsec
            return `<label><input type="checkbox" name="fieldLayer" value="${esc(value)}"
            ${this.compared.has(value) ? 'checked' : ''}>${esc(fieldLabel(item))} ·
            ${radius === null ? 'Error radius unknown' : this.angle(radius)}</label>`
          })
          .join('')}
        ${options.length ? '<button data-act="fitComparison">Fit visible layers</button>' : ''}`
    }
    let geometry = ''
    const point = p.project(region)
    const radius = region.radiusArcsec
    const atCentre =
      this.camera.raDeg === centre(region, 1).raDeg && this.camera.decDeg === region.decDeg
    const circle = this.fieldLayers.find((item) => item.fieldId === id)?.circle
    if (point && circle && radius !== null && this.layers.has('X-ray')) {
      if (atCentre) {
        geometry += `<circle class="errorRing" cx="${point.x}" cy="${point.y}" r="${p.scale * Math.tan(radius * arcsecond)}"/>`
      } else {
        const d = circlePath(circle, p)
        if (d) geometry += `<path class="errorRing" d="${d}"/>`
      }
    }
    for (const layer of this.visibleComparisons) {
      const position = p.project(layer)
      const d = layer.circle ? circlePath(layer.circle, p) : ''
      geometry += `<g class="fieldLayer" role="img" aria-label="${esc(fieldLabel(layer))}"><title>${esc(fieldLabel(layer))} · ${layer.radiusArcsec === null ? 'Error radius unknown' : this.angle(layer.radiusArcsec)}</title>
          ${d ? `<path class="fieldComparisonRing" d="${d}"/>` : ''}
          ${position ? `<rect class="fieldLayerDot" x="${position.x - 3}" y="${position.y - 3}" width="6" height="6"/>` : ''}
          </g>`
    }
    let html = ''
    for (const candidate of this.visibleCandidates) {
      const v = p.project(candidate)
      if (!v || v.x < 0 || v.x > p.w || v.y < 0 || v.y > p.h) continue
      geometry += `<circle class="fieldCandidateDot" cx="${v.x}" cy="${v.y}" r="2.5" role="img" aria-label="${esc(candidate.objectId)}"/>`
      if (candidate === this.obs)
        html += `<button class="marker fieldObs" data-act="evidence" style="left:${v.x}px;top:${v.y}px" aria-label="Inspect ${esc(candidate.objectId)}"></button>`
    }
    return `<svg class="fieldGeometry" width="${p.w}" height="${p.h}" role="group" aria-label="J2000 position geometry">${geometry}</svg>${html}`
  }
  private angle(arcseconds: number) {
    const [factor, suffix] = angularUnits[this.units]
    return Number((arcseconds / factor).toPrecision(6)) + suffix
  }
  private drawScale(p?: ReturnType<typeof plane>) {
    get('fieldScale').hidden = !p
    const label = get('fieldScaleLabel')
    const bar = get('fieldScaleBar')
    if (!p) {
      label.textContent = ''
      bar.style.removeProperty('width')
      return
    }
    const scaleWidth = (unit: number) => p.scale * Math.tan(unit * arcsecond)
    let unit = this.scaleArcsec
    while (scaleWidth(unit) > p.w * 0.4) unit /= 2
    label.textContent = this.angle(unit)
    bar.style.width = `${scaleWidth(unit)}px`
  }
  private drawLegend(field: Position | SkyLocation | undefined) {
    if (!field) {
      get('legend').innerHTML = types
        .filter((type) => this.layers.has(type))
        .map((type) => `<span>${symbol(type)}${type}</span>`)
        .join('')
      return
    }
    const selected = this.layers.has('X-ray')
      ? `<span><svg width="20" height="14" aria-hidden="true">
           <path class="fieldCentreKey" d="M7 7h6m-3-3v6"/>
           ${field.radiusArcsec === null ? '' : '<circle class="fieldErrorKey" cx="10" cy="7" r="6"/>'}
         </svg>Field centre</span>`
      : ''
    const compared = this.visibleComparisons.length
      ? `<span><svg width="20" height="14" aria-hidden="true">
           <rect class="fieldLayerDot" x="8" y="5" width="4" height="4"/>
           ${this.visibleComparisons.some((layer) => layer.circle) ? '<circle class="fieldComparisonKey" cx="10" cy="7" r="6"/>' : ''}
         </svg>Compared position</span>`
      : ''
    const candidates = this.visibleCandidates.length
      ? '<span><svg width="20" height="14" aria-hidden="true"><circle class="fieldCandidateDot" cx="10" cy="7" r="2.5"/></svg>Optical candidate</span>'
      : ''
    get('legend').innerHTML = selected + compared + candidates
  }
  draw() {
    const { w, h } = this.size
    if (!w || !h) {
      // A disabled or collapsed map must not retain an earlier drawing
      // generation, including hidden labels, comparison choices or pixels.
      this.pointsKey = this.skyKey = this.fieldControlKey = ''
      this.root.classList.remove('local')
      get('whole').hidden = get('fieldControls').hidden = true
      get('points').replaceChildren()
      get('fieldOptions').replaceChildren()
      get('legend').replaceChildren()
      get('credit').textContent = ''
      this.canvas.width = this.canvas.height = 0
      this.drawScale()
      return
    }
    const dpr = window.devicePixelRatio
    const sky = this.layers.has('Illustrative sky') && !this.previous
    const grid = this.layers.has('Coordinate grid')
    const fast = !!(this.dragging || this.wheelTimer)
    const key = JSON.stringify([this.camera, w, h, sky, grid, dpr, fast, !!this.previous])
    const p = plane(this.camera, w, h)
    if (key !== this.skyKey) {
      this.skyKey = key
      const ctx = this.canvas.getContext('2d')
      this.canvas.width = w * dpr
      this.canvas.height = h * dpr
      ctx?.scale(dpr, dpr)
      if (ctx && sky) this.background(ctx, p, fast)
      if (ctx && grid) {
        if (this.previous) drawFieldGrid(ctx, p, this.camera)
        else drawGrid(ctx, p)
      }
      this.root.classList.toggle('local', !!this.previous)
      get('whole').hidden = !this.previous
    }
    get('fieldControls').hidden = !this.previous
    const field = this.previous ? this.region : undefined
    this.drawLegend(field)
    this.drawScale(field ? p : undefined)
    const activeLayer = field && this.fieldLayers.find((item) => item.fieldId === field.fieldId)
    get('credit').textContent = field
      ? `${activeLayer?.refines ? 'Refinement · ' : ''}E left · N up${Math.abs(this.camera.decDeg) === 90 ? ' · RA 0° meridian' : ''}`
      : sky
        ? 'Illustrative sky'
        : ''
    let html = ''
    const visible = this.items.filter(
      (it) =>
        this.layers.has(it.type) &&
        (!it.sample || this.layers.has('Sample markers')) &&
        (!field || it.key === this.selected),
    )
    if (field) html += this.fieldOverlay(p)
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
