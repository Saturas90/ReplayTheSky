import type { Anchor, Received } from './workspace'
import type { EventRow } from './workspace-events'
import { changeView, el, link, restoreControl, routeTo, selectEvent } from './workspace-dom'
import { Viewport } from './overview'
import { plane, type Pixel } from './projection'
import { drawGrid } from './sky'

function target(snapshot: Received, row: EventRow, point: number) {
  const event = snapshot.assessment.events[row.event]
  const { report, claim } = row.positions[point]
  const source = snapshot.cases.reports[report]
  const { detail, target: instrument } = source.claims[claim]
  if (!detail || !('raDeg' in detail) || detail.frame !== 'J2000') throw Error()
  const raDeg = Math.abs(detail.decDeg) === 90 ? 0 : detail.raDeg
  const label = instrument + ' · Circular ' + source.number + ' · Claim ' + (claim + 1)
  const name = event.members.join(' · ') + (event.closedAt ? ' · Historical' : '')
  return { event, name, label, detail, raDeg, decDeg: detail.decDeg, point }
}
type Target = ReturnType<typeof target>

function grid(ctx: CanvasRenderingContext2D, w: number, h: number) {
  ctx.textAlign = 'center'
  ctx.font = '12px Inter, sans-serif'
  ctx.fillStyle = '#b0bcd1'
  for (let i = 0; i <= 12; i++) {
    const x = (w * i) / 12
    const y = (h * i) / 12
    ctx.strokeStyle = '#2c405b'
    ctx.beginPath()
    ctx.moveTo(x, 0)
    ctx.lineTo(x, h)
    ctx.stroke()
    ctx.strokeStyle = i === 6 ? '#64829d' : '#2c405b'
    ctx.beginPath()
    ctx.moveTo(0, y)
    ctx.lineTo(w, y)
    ctx.stroke()
    if (i % (w > 480 ? 1 : 2) === 0) {
      ctx.fillText(((360 - i * 30) % 360) + '°', x, -11)
      ctx.textAlign = 'right'
      ctx.fillText(90 - i * 15 + '°', -17, y + 4)
      ctx.textAlign = 'center'
    }
  }
}

function overview(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  positions: Target[],
  marks: HTMLElement,
  picker: HTMLDialogElement,
  href: (id: string) => string,
  restore?: string,
) {
  grid(ctx, w, h)
  const viewport = new Viewport()
  // A new hit area can bridge several groups, including across the seam.
  // Keep every projected centre until all connected groups have been joined.
  type Group = { points: Pixel[]; targets: Target[] }
  const groups: Group[] = []
  for (const p of positions) {
    const [pivot] = viewport.copies({ x: 720 - 2 * p.raDeg, y: 180 - 2 * p.decDeg }, w, h)
    if (!pivot) continue
    const overlaps = (q: Pixel) => {
      const dx = Math.abs(q.x - pivot.x)
      return Math.min(dx, w - dx) < 44 && Math.abs(q.y - pivot.y) < 44
    }
    let connected: Group | undefined
    for (let i = groups.length - 1; i >= 0; i--) {
      const group = groups[i]
      if (!group.points.some(overlaps)) continue
      if (!connected) connected = group
      else {
        connected.points.push(...group.points)
        connected.targets.push(...group.targets)
        groups.splice(i, 1)
      }
    }
    if (connected) {
      connected.points.push(pivot)
      connected.targets.push(p)
    } else groups.push({ points: [pivot], targets: [p] })
  }
  for (const { points, targets } of groups) {
    const pivot = points[0]
    const first = targets[0]
    const title =
      targets.length > 1
        ? 'Choose from ' + targets.length + ' positions'
        : first.name + ' · ' + first.label
    const choose = (t: Target) => {
      const destination = href(t.event.id) + (t.point ? '&point=' + t.point : '')
      history.replaceState({ caseRoute: location.hash, sky: t.event.id + '/' + t.point }, '')
      if (picker.open) picker.close()
      selectEvent(destination)
    }
    const symbol = el('button', '', 'event-symbol')
    symbol.setAttribute('aria-label', title)
    symbol.title = title
    symbol.style.left = pivot.x + 'px'
    symbol.style.top = pivot.y + 'px'
    if (targets.length > 1) symbol.append(el('b', String(targets.length)))
    else symbol.append(el('i'))
    symbol.onclick = () => {
      if (targets.length === 1) return choose(first)
      const close = el('button', 'Close')
      close.onclick = () => picker.close()
      picker.replaceChildren(close, el('h3', title))
      for (const point of targets) {
        const option = el(
          'button',
          point.name + ' · ' + point.label + ' · ' + point.event.id.slice(0, 8),
        )
        option.onclick = () => choose(point)
        picker.append(option)
      }
      picker.showModal()
    }
    symbol.dataset.focus = first.event.id + '/' + first.point
    marks.append(symbol)
    if (pivot.x < 22 || pivot.x > w - 22) {
      const copy = symbol.cloneNode(true) as HTMLButtonElement
      copy.tabIndex = -1
      copy.setAttribute('aria-hidden', 'true')
      // Only the part crossing the seam is interactive at the far edge.
      // Drawing the whole duplicate would put a second centre on the axis.
      const right = pivot.x < 22
      copy.style.left = (right ? pivot.x + w : pivot.x - w) + 'px'
      copy.style.clipPath = right
        ? 'inset(0 ' + (22 + pivot.x) + 'px 0 0)'
        : 'inset(0 0 0 ' + (22 + w - pivot.x) + 'px)'
      copy.onclick = symbol.onclick
      marks.append(copy)
    }
    if (restore && targets.some((p) => p.event.id + '/' + p.point === restore)) {
      symbol.focus({ preventScroll: true })
      symbol.scrollIntoView({ block: 'nearest' })
    }
  }
}

function plot(
  signal: AbortSignal,
  positions: Target[],
  href: (id: string) => string,
  selected?: Target,
) {
  const frame = el('div', '', 'event-plot')
  const canvas = el('canvas')
  canvas.setAttribute('aria-hidden', 'true')
  const marks = el('div', '', 'event-marks')
  const picker = el('dialog', '', 'event-picker')
  picker.setAttribute('aria-label', 'Overlapping positions')
  picker.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') event.stopPropagation()
  })
  frame.append(canvas, marks, picker)
  const unavailable = () =>
    frame.replaceChildren(el('p', 'Sky view unavailable. Use the event list and report links.'))
  // The text list and exact source links work without a drawing surface.
  if (typeof ResizeObserver === 'undefined') {
    unavailable()
    return frame
  }
  let restore = history.state?.caseRoute === location.hash ? history.state.sky : undefined
  const observer = new ResizeObserver(() => {
    if (signal.aborted || !marks.isConnected) return
    const w = marks.clientWidth,
      h = marks.clientHeight
    if (!w || !h) return
    try {
      const scale = window.devicePixelRatio || 1
      canvas.width = Math.round(canvas.clientWidth * scale)
      canvas.height = Math.round(canvas.clientHeight * scale)
      const ctx = canvas.getContext('2d')
      if (!ctx) return unavailable()
      ctx.scale(scale, scale)
      ctx.translate(marks.offsetLeft, marks.offsetTop)
      if (document.activeElement instanceof HTMLElement && marks.contains(document.activeElement))
        restore = document.activeElement.dataset.focus
      marks.replaceChildren()
      if (selected) {
        const camera = plane({ ...selected, fov: 24 }, w, h)
        ctx.save()
        ctx.beginPath()
        ctx.rect(0, 0, w, h)
        ctx.clip()
        drawGrid(ctx, camera)
        ctx.restore()
        const centre = camera.project(selected)
        if (!centre) return unavailable()
        const cross = el('span', '', 'event-symbol centred')
        cross.style.left = centre.x + 'px'
        cross.style.top = centre.y + 'px'
        cross.append(el('i'))
        cross.setAttribute('aria-hidden', 'true')
        marks.append(cross)
      } else {
        overview(ctx, w, h, positions, marks, picker, href, restore)
        restore = undefined
      }
    } catch {
      unavailable()
    }
  })
  observer.observe(marks)
  signal.addEventListener('abort', () => observer.disconnect(), { once: true })
  return frame
}

function positionLink(snapshot: Received, anchor: Anchor, label: string) {
  return link(label, routeTo(snapshot, anchor.report, anchor.claim), 'position-passage')
}

export function sky(
  snapshot: Received,
  signal: AbortSignal,
  href: (id: string) => string,
  row?: EventRow,
  point = 0,
) {
  const panel = el('section', '', 'event-sky')
  const index = snapshot.eventIndex
  const title = el('div', '', 'sky-title')
  title.append(el('h2', row ? 'Selected position' : 'Whole sky'))
  if (row) title.append(link('Whole sky', href('')))
  panel.append(title)
  const selected = row?.positions.length ? target(snapshot, row, point) : undefined
  if (row && !selected) {
    panel.append(el('p', row.unmapped ?? 'No eligible position.'))
    return panel
  }
  if (selected && row) {
    const menu = el('select')
    restoreControl('position', menu)
    menu.setAttribute('aria-label', 'Centre on position')
    row.positions.forEach((_, i) => menu.add(new Option(target(snapshot, row, i).label, String(i))))
    menu.value = String(point)
    menu.onchange = () => {
      changeView(
        href(selected.event.id) + (menu.selectedIndex ? '&point=' + menu.value : ''),
        'position',
      )
    }
    panel.append(menu)
    const { raDeg, decDeg, radiusArcsec } = selected.detail
    const radius = radiusArcsec === null ? 'Radius unknown' : 'Radius ≈ ' + radiusArcsec + '″'
    panel.append(el('small', 'J2000 · RA ≈ ' + raDeg + '° · Dec ≈ ' + decDeg + '° · ' + radius))
    panel.append(positionLink(snapshot, row.positions[point], 'Open position passage'))
  }
  if (!snapshot.display.hideMap) {
    const points = selected
      ? []
      : index.visible.flatMap((i) => {
          const item = index.rows[i]
          return item.positions.map((_, n) => target(snapshot, item, n))
        })
    panel.append(plot(signal, points, href, selected))
    panel.append(
      el(
        'small',
        (selected ? 'Centred field · 24° wide' : 'J2000 · RA 15° = 1 h') + ' · North up · East left',
      ),
    )
    panel.append(
      el(
        'small',
        selected
          ? 'Crosshair marks the reported centre.'
          : 'Symbols mark centres. Numbers group overlapping positions.',
      ),
    )
  }
  return panel
}
