import type { CaseView, Snapshot } from '../core/view'
import { btn, esc, get, icon } from './ui'
import { direction, groups, locationId, Viewport, type Target } from './overview'
import './atlas.css'

const matches = (target: Target, name: string, key: string) =>
  target.event.name === name && locationId(target.position) === key

export class Atlas {
  private root = get('atlas')
  private plot = get('atlasPlot')
  private view = new Viewport()
  private targets: Target[] = []
  private selected = ''
  private locator = ''
  private instruments = new Set<string>()
  private drag?: { x: number; y: number; left: number; top: number }
  private key = ''
  private observer = new ResizeObserver(() => this.draw())

  constructor(
    private pick: (group: Target[]) => void,
    private changed: () => void,
    private filter: () => void,
  ) {
    get('atlasZoom').innerHTML = btn('atlasIn', 'Zoom in', 'plus') + btn('atlasOut', 'Zoom out', 'minus')
    this.observer.observe(this.plot)
    const pan = (dx: number, dy: number) => {
      this.view.set(
        this.view.x + (720 * dx) / this.view.zoom,
        this.view.y + (360 * dy) / this.view.zoom,
        this.view.zoom,
      )
      this.refresh()
    }
    this.plot.onkeydown = (e) => {
      const shifts: Record<string, [number, number]> = {
        ArrowLeft: [-0.1, 0],
        ArrowRight: [0.1, 0],
        ArrowUp: [0, -0.1],
        ArrowDown: [0, 0.1],
      }
      if (shifts[e.key]) pan(...shifts[e.key])
      else if (['=', '+', '-'].includes(e.key)) this.zoom(e.key === '-' ? 0.5 : 2)
      else if (e.key === 'Home') this.reset()
      else return
      e.preventDefault()
    }
    const ratio = (e: MouseEvent) => {
      const box = this.plot.getBoundingClientRect()
      return { x: (e.clientX - box.left) / box.width, y: (e.clientY - box.top) / box.height }
    }
    this.plot.onwheel = (e) => {
      e.preventDefault()
      const { x, y } = ratio(e)
      this.view.scale(e.deltaY < 0 ? 1.3 : 1 / 1.3, x, y)
      this.refresh()
    }
    this.plot.onpointerdown = (e) => {
      if (e.button || !e.isPrimary || (e.target as Element).closest('button')) return
      this.drag = { ...ratio(e), left: this.view.x, top: this.view.y }
      this.plot.setPointerCapture(e.pointerId)
    }
    this.plot.onlostpointercapture = () => {
      this.drag = undefined
    }
    this.plot.onpointermove = (e) => {
      const { x, y } = ratio(e)
      const d = this.drag
      if (d && this.plot.hasPointerCapture(e.pointerId)) {
        this.view.set(
          d.left + ((d.x - x) * 720) / this.view.zoom,
          d.top + ((d.y - y) * 360) / this.view.zoom,
          this.view.zoom,
        )
        this.refresh()
      }
      this.readout(x, y)
    }
    this.plot.onpointerleave = () => this.readout()
    get('atlasFilters').onchange = (e) => {
      const input = e.target as HTMLInputElement
      if (input.checked) this.instruments.add(input.value)
      else this.instruments.delete(input.value)
      this.filter()
    }
  }

  get active() {
    return !this.root.hidden
  }
  set active(on: boolean) {
    this.root.hidden = !on
    get('map').classList.toggle('allSky', on)
    if (!on) {
      this.drag = undefined
      this.targets = []
      this.key = ''
      get('atlasSymbols').replaceChildren()
      get('atlasFilters').replaceChildren()
      delete get('atlasFilters').dataset.content
      get('atlasGrid').replaceChildren()
      get('atlasCount').textContent = get('atlasCoord').textContent = ''
      get('atlasScale').textContent = ''
      this.instruments.clear()
      this.view.set()
    }
  }
  reset() {
    this.view.set()
    this.refresh()
  }
  zoom(factor: number) {
    const target = this.targets.find((t) => matches(t, this.selected, this.locator))
    if (factor > 1 && target && this.view.copies(target.position.overview, 1, 1).length) {
      const { x, y } = target.position.overview
      this.view.set(x, y, this.view.zoom * factor)
    } else this.view.scale(factor)
    this.refresh()
  }
  private refresh() {
    this.draw()
    this.changed()
  }
  private readout(x = 0.5, y = 0.5) {
    const d = direction(this.view.world(x, y))
    get('atlasCoord').textContent = `RA ${d.raDeg.toFixed(3)}°   Dec ${d.decDeg.toFixed(3)}°`
  }
  focus() {
    const target = this.plot.querySelector<HTMLElement>('.skyHit[aria-pressed=true]:not([aria-hidden])')
    ;(target ?? this.plot).focus({ preventScroll: true })
  }
  restore(params: URLSearchParams) {
    const camera = ['x', 'y', 'z'].map((k) => Number(params.get(k)))
    if (camera.every(Number.isFinite) && camera[2] >= 1) this.view.set(...camera)
    this.instruments = new Set(params.getAll('instrument'))
  }
  save(params: URLSearchParams) {
    const { x, y, zoom } = this.view
    params.set('x', String(x))
    params.set('y', String(y))
    params.set('z', String(zoom))
    for (const layer of this.instruments) params.append('instrument', layer)
  }
  update(
    snapshot: Snapshot,
    chosen: CaseView | undefined,
    locator: string,
    centre: boolean,
    visible: CaseView[] = snapshot.events,
  ) {
    if (!this.active) return
    this.selected = chosen?.name ?? ''
    const chosenPoint = chosen?.position ?? chosen?.point
    this.locator = locator || (chosenPoint ? locationId(chosenPoint) : '')
    const targets = visible.flatMap((event) => event.directions.map((position) => ({ event, position })))
    // Chart layers are independent of case filters, even with no matches.
    const layers = [
      ...new Set(snapshot.events.flatMap((e) => e.directions.map((p) => p.instrument))),
    ].sort()
    for (const k of this.instruments) if (!layers.includes(k)) this.instruments.delete(k)
    const current = targets.find((t) => matches(t, this.selected, this.locator))
    if (centre && !current && chosen?.directions.length) {
      this.view.set()
      this.instruments.clear()
    }
    if (centre && current) {
      this.view.set(current.position.overview.x, current.position.overview.y, this.view.zoom)
      if (this.instruments.size) this.instruments.add(current.position.instrument)
    }
    this.targets = targets.filter((t) =>
      this.instruments.size
        ? this.instruments.has(t.position.instrument)
        : !t.event.position ||
          locationId(t.position) === locationId(t.event.position) ||
          matches(t, this.selected, this.locator),
    )
    const panel = get('atlasFilters')
    const html = layers
      .map((name) => `<label><input type="checkbox" value="${esc(name)}">${esc(name)}</label>`)
      .join('')
    if (panel.dataset.content !== html) {
      const previous = panel.querySelector<HTMLInputElement>('input:focus')?.value
      panel.dataset.content = html
      panel.innerHTML = html
      if (previous)
        [...panel.querySelectorAll('input')].find((input) => input.value === previous)?.focus()
    }
    for (const input of panel.querySelectorAll('input'))
      input.checked = this.instruments.has(input.value)
    get('atlasCount').textContent =
      `${new Set(this.targets.map((t) => t.event.name)).size} of ${visible.length} cases mapped`
    this.draw()
  }
  private draw() {
    if (!this.active) return
    const w = this.plot.clientWidth,
      h = this.plot.clientHeight
    if (!w || !h) {
      this.key = ''
      get('atlasSymbols').replaceChildren()
      get('atlasGrid').replaceChildren()
      get('atlasScale').textContent = get('atlasCoord').textContent = ''
      return
    }
    this.readout()
    const { x, y, zoom } = this.view
    const key = JSON.stringify([
      x,
      y,
      zoom,
      w,
      h,
      this.selected,
      this.locator,
      this.targets.map((t) => [t.event.name, t.position]),
    ])
    if (this.key === key) return
    this.key = key
    get('atlasScale').textContent = `${Number(zoom.toFixed(2))}×`
    const grid = []
    const step = zoom >= 32 ? 1 : zoom >= 8 ? 5 : zoom >= 2 ? 15 : 30
    for (let ra = 0; ra < 360; ra += step) {
      for (const p of this.view.copies({ x: 720 - 2 * ra, y }, w, h)) {
        grid.push(
          `<path d="M${p.x} 0v${h}"/><text x="${p.x}" y="-12" text-anchor="middle">${ra}°</text>`,
        )
      }
    }
    for (let dec = -90; dec <= 90; dec += step / 2) {
      const p = this.view.copies({ x, y: 180 - 2 * dec }, w, h)[0]
      if (p)
        grid.push(
          `<path class="${dec === 0 ? 'equator' : ''}" d="M0 ${p.y}h${w}"/><text x="-9" y="${p.y + 4}" text-anchor="end">${dec}°</text>`,
        )
    }
    get('atlasGrid').innerHTML = grid.join('')
    const marks = get('atlasSymbols')
    const focused = marks.contains(document.activeElement)
    marks.replaceChildren()
    for (const group of groups(this.targets, this.view, w, h)) {
      const selected = group.find((t) => matches(t, this.selected, this.locator))
      const anchor = selected ?? group[0]
      const title =
        group.length > 1
          ? `Choose from ${group.length} positions · ${group.map((t) => t.event.name + ' ' + t.position.instrument).join(', ')}`
          : `${anchor.event.name} · ${anchor.position.instrument}`
      this.view.copies(anchor.position.overview, w, h, 22).forEach((p, index) => {
        const el = document.createElement('button')
        el.type = 'button'
        el.className = 'skyHit'
        el.setAttribute('aria-label', title)
        el.setAttribute('aria-pressed', String(!!selected))
        el.style.left = p.x + 'px'
        el.style.top = p.y + 'px'
        if (index) {
          el.tabIndex = -1
          el.setAttribute('aria-hidden', 'true')
        }
        el.innerHTML =
          group.length > 1
            ? `<strong>${group.length}</strong>`
            : `<svg width="32" height="32" viewBox="-16 -16 32 32" aria-hidden="true"><circle r="8"/><path d="M0 -15v8m0 14v8M-15 0h8m14 0h8"/></svg>`
        if (selected && !index && group.length === 1 && p.x >= 0 && p.x <= w) {
          const label = document.createElement('span')
          label.className = 'skyName'
          label.textContent = anchor.event.name
          label.style.transform = `translateX(${p.x > w - 108 ? '-100%' : p.x < 108 ? '0' : '-50%'})`
          if (p.y > h - 34) label.classList.add('above')
          el.append(label)
        }
        el.onclick = () => this.pick(group)
        marks.append(el)
      })
    }
    if (focused) this.focus()
  }
}

export const atlasLayerButton = `<button id="atlasButton" data-act="atlas" hidden>${icon('layers', 18)}Whole sky</button>`
