import './style.css'
import type { Snapshot, Policy } from '../core/view'
import { Atlas } from './atlas'
import {
  allEvents,
  bindFilters,
  filterCount,
  filterForm,
  listing,
  matches,
  readFilters,
  saveFilters,
  type Filters,
} from './catalog'
import { locationId, type Target } from './overview'
import { SkyMap } from './map'
import { Timeline, displayedNs, displayedTime, interval, validStep, type Move } from './timeline'
import {
  linkPolicy,
  policies,
  policyFor,
  requestFor,
  focusControl,
  focusToken,
  linkFor,
  readLink,
} from './navigation'
import { comparison, details, evidence } from './details'
import { get, btn, esc, icon, clock, date, external, storage, preciseClock } from './ui'

get('actions').innerHTML =
  btn('search', 'Search', 'search') + btn('settings', 'Settings', 'settings', 27)
get('glass').innerHTML = icon('search', 23)
const search = get<HTMLInputElement>('search'),
  results = get('results')
const modal = get<HTMLDialogElement>('modal')
const aside = get('details')
const sky = new SkyMap(() => saveView())
const timeline = new Timeline(load, () => saveView())
function pickPosition(group: Target[]) {
  if (group.length === 1) {
    const { event, position } = group[0]
    saveView()
    choose(event.name, false, locationId(position))
    saveView(true)
  } else {
    dialog(
      'Overlapping positions',
      '<p>Choose an event and instrument at this cutoff.</p><div class="choices">' +
        group
          .map(
            ({ event, position: p }) =>
              `<button data-event="${esc(event.name)}" data-locator="${esc(locationId(p))}">${esc(event.name)} · ${esc(p.instrument)} · GCN ${esc(p.circularId)} #${p.ordinal} · RA ${p.raDeg}° Dec ${p.decDeg}°</button>`,
          )
          .join('') +
        '</div>',
      'picker',
    )
  }
}
const atlas = new Atlas(
  pickPosition,
  () => saveView(),
  () => {
    render()
    saveView()
  },
)
let locator = ''
let navigating = false
let savedFrame = 0
// A camera belongs to both cursors. Editing just the cutoff on an otherwise
// valid link cannot carry a later target or zoom into the new view.
function viewportAt() {
  return [
    state.revision,
    state.mode,
    state.clock,
    state.at,
    state.ns,
    state.axis,
    state.observed,
    state.observedNs,
  ].join('.')
}
function saveView(push = false, focus = focusToken()) {
  if (!state || navigating) return
  const p = linkFor(state)
  p.set('view', atlas.active ? 'atlas' : 'map')
  if (tab !== 'map') p.set('tab', tab)
  if (selected) p.set('event', selected)
  if (simulated) p.set('sample', simulated)
  const preferred = current()?.position
  const origin = locator || (preferred ? locationId(preferred) : '')
  if (origin) p.set('position', origin)
  const point = selection().obs
  if (point) p.set('candid', point.candid)
  if (modal.open && modal.dataset.kind === 'evidence') p.set('evidence', '1')
  const image = modal.querySelector<HTMLElement>('.tabs [aria-pressed=true]')?.dataset.image
  if (modal.open && image !== undefined) p.set('image', image)
  if (expanded) p.set('expanded', '1')
  if (!open) p.set('closed', '1')
  saveFilters(p, filters, state.events)
  if (atlas.active) atlas.save(p)
  sky.save(p)
  timeline.save(p)
  if (
    p.has('fov') ||
    p.has('span') ||
    (atlas.active && (p.get('z') !== '1' || p.get('x') !== '360' || p.get('y') !== '180'))
  )
    p.set('viewportAt', viewportAt())
  if (modal.open && !['image', 'evidence'].includes(modal.dataset.kind ?? ''))
    focus = focusToken(lastFocus)
  const url = '#sky?' + p
  const entry = {
    focus,
    searching: !results.hidden,
    returnTo: modal.open ? focusToken(lastFocus) : undefined,
  }
  if (push && (url !== location.hash || (history.state?.searching && results.hidden)))
    history.pushState(entry, '', url)
  else history.replaceState(entry, '', url)
}
function leaveAtlas(keepPosition = false) {
  atlas.active = false
  if (!keepPosition) locator = ''
}
function showAtlas() {
  timeline.pause()
  if (!current()) {
    selected = entries()[0]?.name ?? ''
    simulated = ''
  }
  atlas.active = true
  expanded = false
  render()
  atlas.focus()
}
const small = matchMedia('(max-width: 1000px)')
let state: Snapshot
let selected = '',
  simulated = '',
  candid = ''
let tab = 'map',
  expanded = false,
  open = true
let lastFocus: HTMLElement | null = null,
  previousDetails = ''
let activeResult = -1
let filters = allEvents
let fromSaved = false
let generation = 0,
  controller: AbortController | undefined
let failedMove: Move | undefined
let saved: string[] = []
try {
  const values = JSON.parse(storage('saved') ?? '[]')
  if (Array.isArray(values)) saved = values.filter((x) => typeof x === 'string')
} catch {
  /* Ignore unrecognized local preferences. */
}
const current = () => state.events.find((e) => e.name === selected)
const sample = () => state.markers.find((m) => m.id === simulated)
const observation = () =>
  current()?.detections.find((d) => d.candid === candid) ?? current()?.detections.at(-1)

for (const key of ['reduce', 'large']) {
  const checkbox = get<HTMLInputElement>(key)
  const preferred = key === 'reduce' && matchMedia('(prefers-reduced-motion: reduce)').matches
  checkbox.checked = (storage(key) ?? String(preferred)) === 'true'
  const apply = () => document.body.classList.toggle(key, checkbox.checked)
  apply()
  checkbox.onchange = () => {
    storage(key, String(checkbox.checked))
    apply()
  }
}
document.addEventListener(
  'error',
  (e) => {
    if (e.target instanceof HTMLImageElement) {
      const warning = document.createElement('span')
      warning.className = 'missing'
      warning.textContent = 'Image unavailable'
      e.target.replaceWith(warning)
    }
  },
  true,
)

function clearDialog() {
  if (modal.open) modal.close()
  delete modal.dataset.kind
  modal.replaceChildren()
}

function navigationLock(locked: boolean) {
  navigating = locked
  for (const el of document.querySelectorAll<HTMLElement>('header,main,footer')) el.inert = locked
}

function clearView() {
  navigationLock(true)
  timeline.pause()
  document.getElementById('datasetPicker')?.remove()
  clearDialog()
  closeMenus()
  hideResults()
  setFilters(allEvents)
  fromSaved = false
  selected = simulated = candid = ''
  expanded = false
  open = true
  leaveAtlas()
  sky.reset()
  switchTab('map')
  get<HTMLInputElement>('skipGaps').checked = false
  // Back changes the URL synchronously. Do not retain a later snapshot or
  // cached pixels under the earlier link while its replacement is pending.
  if (state) {
    previousDetails = ''
    aside.hidden = true
    aside.replaceChildren()
    get('catalog').replaceChildren()
    sky.update({ ...state, events: [], markers: [] }, undefined, undefined, undefined)
    timeline.clear()
  }
  get('policy').hidden = true
  get('delivery').removeAttribute('aria-description')
  get('delivery').removeAttribute('title')
  for (const key of ['policy', 'delivery', 'announcer', 'elapsed', 'date', 'clock', 'fixedCutoff'])
    get(key).textContent = ''
}

function navigate() {
  clearView()
  const link = readLink()
  void load(
    link
      ? {
          at: Number(link.get('at')),
          ns: Number(link.get('ns')),
          observedNs: Number(link.get('observedNs')),
          observed: link.has('observed') ? Number(link.get('observed')) : undefined,
        }
      : {},
    link,
  )
}

function chooseDataset(opening: Snapshot) {
  history.replaceState(null, '', '#sky?set=unavailable')
  document.body.append(get<HTMLTemplateElement>('datasetChoice').content.cloneNode(true))
  const picker = get<HTMLDialogElement>('datasetPicker')
  get('datasetName').textContent = opening.source
  picker.oncancel = (e) => e.preventDefault()
  get('useDataset').onclick = reset
  picker.showModal()
}

function restoreLink(link: URLSearchParams) {
  const name = link.get('event')
  const requested = readFilters(link, state)
  selected = name ?? ''
  simulated = link.get('sample') ?? ''
  atlas.active = link.get('view') !== 'map'
  const event = current()
  const point = link.get('candid')
  const image = link.get('image')
  const inspection = image !== null || link.has('evidence')
  // Never let render() or saveView() default to another observation after
  // rejecting a link, even when only the camera or filters failed validation.
  const unavailable = () => {
    selected = simulated = locator = candid = ''
    switchTab('events')
    get('announcer').textContent = 'Case unavailable at this time. Choose from Events.'
    return false
  }
  if (
    (name && !event) ||
    (simulated && (!sample() || name)) ||
    (point !== null &&
      (!point ||
        link.getAll('candid').length !== 1 ||
        !event?.detections.some((d) => d.candid === point))) ||
    (image !== null && (!point || link.getAll('image').length !== 1 || !/^[012]$/.test(image)))
  )
    return unavailable()
  const position = link.get('position')
  const target = link.get('tab')
  if (target === 'events' || target === 'saved') switchTab(target)
  // Parameters from a later position or detection cannot supply a camera,
  // comparison, search term, dialog or focus to this earlier view.
  if (
    !requested ||
    ((['fov', 'span', 'ra', 'dec', 'field', 'scale'].some((k) => link.has(k)) ||
      (link.get('z') !== null &&
        (link.get('z') !== '1' || link.get('x') !== '360' || link.get('y') !== '180')) ||
      link.has('viewportAt')) &&
      link.get('viewportAt') !== viewportAt()) ||
    link.getAll('compare').some((id) => !event?.fieldLayers.some((p) => p.fieldId === id)) ||
    link
      .getAll('instrument')
      .some((id) => !state.events.some((e) => e.directions.some((p) => p.instrument === id))) ||
    (position && !event?.directions.some((p) => locationId(p) === position)) ||
    Number(link.get('at')) !== state.at ||
    (state.observed !== undefined && Number(link.get('observed')) !== state.observed)
  )
    return inspection || event?.detections.length ? unavailable() : false
  setFilters(requested)
  if ((event && !matches(event, filters)) || (simulated && filterCount(filters))) {
    if (inspection || point !== null) return unavailable()
    selected = simulated = ''
    return false
  }
  locator = position ?? ''
  candid = point ?? ''
  // Report-only evidence (including an alternate position) has no observation.
  if (inspection && (selection().obs?.candid ?? null) !== point) return unavailable()
  open = !link.has('closed')
  expanded = link.has('expanded')
  if (atlas.active) atlas.restore(link)
  return true
}

function validRemainder(ns: unknown): ns is number {
  return typeof ns === 'number' && Number.isInteger(ns) && ns >= 0 && ns < 1000000
}

function showPolicy() {
  const choice = policyFor(state.mode, state.clock)!
  const delivery = get('delivery')
  delivery.textContent = choice.label
  delivery.title = choice.label + ' · Change replay mode'
  delivery.setAttribute('aria-description', choice.label)
  const policy = get('policy')
  policy.hidden = state.mode === 'synthetic'
  policy.innerHTML = policy.hidden
    ? ''
    : `<b>${choice.label}</b> · ${choice.note} ` +
      state.notices
        .map(
          (n) =>
            `<span>GCN ${esc(n.circularId)} · ${date(n.publishedAt, false)} ${preciseClock(n.publishedAt)} UTC</span>`,
        )
        .join(' · ')
}

function choosePolicy() {
  dialog(
    'Replay mode',
    `<p>Keep the current knowledge cutoff and axis. Changing mode clears selections and filters.</p>
    <div class="choices">${policies.map((p, i) => `<button data-policy="${i}" aria-pressed="${p.mode === state.mode && p.clock === state.clock}">${p.label}</button>`).join('')}</div>
    ${policies.map((p) => `<p><b>${p.label}</b> · ${p.note}</p>`).join('')}`,
    'mode',
  )
  modal.querySelector<HTMLElement>('[aria-pressed=true]')?.focus()
}

function changePolicy(policy: Policy) {
  if (policy.mode === state.mode && policy.clock === state.clock) return modal.close()
  clearDialog()
  timeline.request({
    at: state.at,
    ns: state.ns,
    observed: state.observed,
    observedNs: state.observedNs,
    policy,
  })
}

// Reject a mixed response as a whole. Only Rust selects the evidence prefix.
function matchesClock(data: Snapshot) {
  const { mode, clock, notices, markers, events, milestones, at } = data
  const visible = (time: number, ns = 0) =>
    Number.isSafeInteger(time) &&
    validRemainder(ns) &&
    (time < displayedTime(data) || (time === displayedTime(data) && ns <= displayedNs(data)))
  if (mode !== 'synthetic' && markers.length) return false
  if (notices.length && (mode !== 'strict' || clock !== 'public')) return false
  if (milestones.some((m) => !visible(m.at, m.ns))) return false
  if (mode === 'strict')
    return (
      events.length === 0 &&
      milestones.every(
        (m) => data.axis === 'knowledge' && !m.ns && notices.some((n) => n.publishedAt === m.at),
      )
    )
  const available = (time: number | null) =>
    mode === 'reconstruction' ? time === null : time !== null && time <= at
  return events.every(
    (e) =>
      e.openedAt <= at &&
      e.reports.every((r) => r.publishedAt <= at && available(r.availableAt)) &&
      e.detections.every(
        (d) =>
          visible(d.observedAt, d.observedNs) &&
          available(d.availableAt) &&
          !d.cutouts?.some((image) =>
            mode === 'reconstruction'
              ? image.receivedAt !== null || image.src !== null || image.provenance
              : image.receivedAt !== null && image.receivedAt > at,
          ),
      ),
  )
}

async function readSnapshot(response: Response): Promise<Snapshot> {
  if (!response.ok) throw Error('Replay unavailable')
  const data: Snapshot = await response.json()
  if (
    typeof data.source !== 'string' ||
    !Object.hasOwn(replayModes, data.source) ||
    typeof data.revision !== 'string' ||
    !data.revision ||
    !policyFor(data.mode, data.clock) ||
    !Array.isArray(data.notices) ||
    data.notices.some(
      (n) =>
        typeof n.circularId !== 'string' ||
        !Number.isSafeInteger(n.publishedAt) ||
        n.publishedAt > data.at,
    ) ||
    !Array.isArray(data.milestones) ||
    !Array.isArray(data.events) ||
    !Array.isArray(data.markers) ||
    !Number.isSafeInteger(data.start) ||
    !Number.isSafeInteger(data.end) ||
    !Number.isSafeInteger(data.windowEnd) ||
    !Number.isFinite(data.fov) ||
    !Number.isSafeInteger(data.at) ||
    data.at < data.start ||
    data.at > data.end ||
    !validRemainder(data.ns) ||
    (data.at === data.end && data.ns !== 0) ||
    (data.observed === undefined
      ? data.axis !== 'knowledge' || data.observedNs !== undefined
      : data.axis !== 'observation' ||
        !Number.isSafeInteger(data.observed) ||
        data.observed < data.start ||
        data.observed > data.at ||
        !validRemainder(data.observedNs) ||
        (data.observed === data.at && data.observedNs > data.ns)) ||
    !matchesClock(data)
  )
    throw Error('Unknown replay dataset')
  return data
}

async function load(move: Move = {}, link?: URLSearchParams) {
  const { at, step, active, observed } = move
  const id = ++generation
  controller?.abort()
  controller = new AbortController()
  const options = { signal: controller.signal, cache: 'no-store' as const }
  const stale = () => id !== generation || (active && !active())
  const restoring = navigating
  const push = !restoring && !move.replace
  // Keep the initiating control in Back history when Retry repeats this move.
  if (push && move !== failedMove) saveView()
  failedMove = undefined
  get('fault').hidden = true
  clearDialog()
  let applying = false
  try {
    let installed = state
    let policy: Policy = move.policy ?? (restoring ? policies[0] : state)
    if (link) {
      // Check the installed dataset at the empty opening boundary before
      // requesting a linked cutoff. Never open a different dataset implicitly.
      installed = await readSnapshot(await fetch('/api/view?at=0', options))
      if (stale()) return
      const linked = linkPolicy(link, installed)
      if (!linked) return chooseDataset(installed)
      policy = linked
    }
    const args = at === undefined ? '' : requestFor(installed, move, policy)
    const response = await fetch('/api/view' + args, options)
    if (response.status === 400 && at !== undefined && !stale()) {
      const current = await readSnapshot(await fetch('/api/view?at=0', options))
      if (stale()) return
      if (current.source !== installed.source || current.revision !== installed.revision) {
        history.replaceState(null, '', '#sky?set=unavailable')
        navigate()
        return
      }
    }
    const data = await readSnapshot(response)
    if (stale()) return
    if (
      at !== undefined &&
      (installed.source !== data.source ||
        installed.revision !== data.revision ||
        installed.start !== data.start ||
        installed.end !== data.end ||
        installed.windowEnd !== data.windowEnd)
    )
      throw Error('Dataset changed')
    if (
      data.mode !== policy.mode ||
      data.clock !== policy.clock ||
      (observed === undefined) !== (data.observed === undefined) ||
      !validStep(move, data) ||
      (at !== undefined &&
        (!step || observed !== undefined) &&
        (data.at !== at || data.ns !== (move.ns ?? 0))) ||
      (!step &&
        typeof observed === 'number' &&
        (data.observed !== observed || data.observedNs !== (move.observedNs ?? 0)))
    )
      throw Error('Mismatched replay')
    // A user can reopen evidence while this request is in flight.
    applying = true
    clearDialog()
    const previous = state
    const axisChanged = (previous?.observed === undefined) !== (data.observed === undefined)
    const changedClock = !restoring && (data.mode !== previous.mode || data.clock !== previous.clock)
    if (restoring || axisChanged || changedClock) {
      timeline.reset(data)
    }
    const subMillisecondRewind =
      !restoring &&
      displayedTime(data) === displayedTime(previous) &&
      displayedNs(data) < displayedNs(previous)
    const rewound =
      !restoring &&
      (changedClock ||
        data.at < previous.at ||
        displayedTime(data) < displayedTime(previous) ||
        subMillisecondRewind)
    if (
      rewound ||
      (!restoring &&
        (filters.miss ||
          (filters.q && !previous.events.some((e) => matches(e, { ...allEvents, q: filters.q })))))
    ) {
      setFilters(rewound ? allEvents : { ...filters, q: '', miss: false })
      hideResults()
    }
    if (rewound) {
      aside.scrollTop = 0
      if (atlas.active) {
        atlas.active = false
        atlas.active = true
      }
    }
    if (changedClock) {
      selected = simulated = candid = locator = ''
      expanded = false
      open = true
      fromSaved = false
    }
    if (changedClock || subMillisecondRewind) sky.reset()
    state = data
    showPolicy()
    // A status can disappear on a forward step too, for example when a
    // proposed detection gains support. Never retain a synthetic option.
    if (
      !restoring &&
      filters.status &&
      !state.events.some((e) => matches(e, { ...allEvents, status: filters.status }))
    )
      setFilters({ ...filters, status: '' })
    get('announcer').textContent = state.milestones.at(-1)?.label ?? 'No changes at this time'
    get('elapsed').textContent = move.skip ? '+' + interval(previous, data) : ''
    const valid = link && restoreLink(link)
    if (!link && !entries().some((event) => event.name === selected) && !sample()) {
      selected = entries()[0]?.name ?? ''
      simulated = ''
      expanded = false
    }
    if (!current()?.directions.some((p) => locationId(p) === locator)) locator = ''
    if (!current()?.detections.some((d) => d.candid === candid)) candid = ''
    timeline.update(data)
    render()
    if (changedClock) get('delivery').focus()
    if (restoring) {
      navigationLock(false)
      if (valid) {
        timeline.restore(link)
        sky.restore(link)
        if (tab === 'map' && open && current()) {
          const image = link.get('image')
          if (image || link.has('evidence')) {
            if (!focusControl(history.state?.returnTo))
              aside.querySelector<HTMLElement>('.sources [data-act="evidence"]')?.focus()
          }
          if (image && selection().obs) openImage(Number(image))
          else if (link.has('evidence')) openEvidence()
        }
        if (history.state?.searching) {
          get('searchBox').classList.add('show')
          showResults()
        }
        focusControl(history.state?.focus)
      } else if (link && tab === 'events') {
        document.querySelector<HTMLElement>('nav [aria-current]')?.focus()
      }
    }
    // Keep rapid playback below browser history update limits. Pausing
    // immediately writes the last confirmed frame through Timeline.changed.
    if (active && !push && performance.now() - savedFrame < 250) return
    if (active) savedFrame = performance.now()
    if (link || !restoring) saveView(push)
  } catch {
    if (id !== generation || (!applying && stale())) return
    if (applying) {
      // A malformed nested record can still fail while painting. Discard
      // all panels together and let Retry restore the last pinned view.
      clearView()
    } else {
      timeline.pause()
      if (!restoring) {
        timeline.update(state)
        // Retry one request, without the cancelled playback run's liveness check.
        failedMove = { ...move, active: undefined }
      }
    }
    get('fault').hidden = false
  }
}

function selection() {
  const original = current()
  const eligible = original?.directions ?? []
  const direction =
    eligible.find((p) => locationId(p) === locator) ?? (eligible.length === 1 ? eligible[0] : undefined)
  const alternate =
    direction && (!original?.position || locationId(original.position) !== locationId(direction))
  const e =
    alternate && original
      ? {
          ...original,
          point: direction,
          position:
            direction.radiusArcsec === null
              ? null
              : { ...direction, radiusArcsec: direction.radiusArcsec },
        }
      : original
  return { e, obs: alternate ? undefined : observation() }
}
function render(select = false) {
  const { e, obs } = selection()
  const m = sample()
  const visible = open && !!(e || m) && tab === 'map'
  aside.hidden = !visible
  aside.classList.toggle('expanded', expanded)
  document.querySelector('main')!.classList.toggle('inspecting', visible)
  const key = JSON.stringify([e, m, obs?.candid, saved.includes(selected), expanded, visible])
  if (key !== previousDetails) {
    previousDetails = key
    aside.innerHTML = visible ? details(e, m, obs, saved.includes(selected), expanded) : ''
    aside
      .querySelector('[data-act="bookmark"]')
      ?.setAttribute('aria-pressed', String(saved.includes(selected)))
  }
  const count = filterCount(filters)
  const display = count ? { ...state, events: entries(), markers: [] } : state
  get('noMatches').hidden = !count || !!display.events.length || tab !== 'map'
  get('layers').querySelector<HTMLInputElement>('[value="Sample markers"]')!.parentElement!.hidden =
    !display.markers.length
  sky.update(display, e, m, obs, select)
  atlas.update(state, e, locator, select, display.events)
  renderCatalog()
  if (!results.hidden) showResults()
}

function switchTab(name: string) {
  tab = name
  document.querySelectorAll<HTMLButtonElement>('nav button').forEach((b) => {
    if (b.dataset.act === name) b.setAttribute('aria-current', 'page')
    else b.removeAttribute('aria-current')
  })
  const mapActive = name === 'map'
  get('catalog').hidden = mapActive
  get('map').tabIndex = mapActive ? 0 : -1
  for (const id of ['points', 'tools', 'layers', 'atlas']) get(id).inert = !mapActive
}
function setTab(name: string) {
  if (name !== 'map') timeline.pause()
  switchTab(name)
  render()
}
function entries(onlySaved = false) {
  return state.events.filter((e) => (!onlySaved || saved.includes(e.name)) && matches(e, filters))
}
function setFilters(next: Filters) {
  filters = next
  if (search.value.trim() !== next.q || !next.q) search.value = next.q
  search.placeholder = next.miss ? 'No matching name' : 'Find an event'
  const count = filterCount(next)
  if (!count) get('noMatches').hidden = true
  const indicator = get('filterCount')
  indicator.hidden = !count
  indicator.textContent = count ? String(count) : ''
  indicator.title = count ? `${count} active event ${count === 1 ? 'filter' : 'filters'}` : ''
  indicator.parentElement!.setAttribute('aria-description', indicator.title)
}
function applyFilters(next: Filters, deliberate = true) {
  if (deliberate) saveView()
  setFilters(next)
  activeResult = -1
  if (filterCount(next)) simulated = ''
  if (selected && !entries().some((e) => e.name === selected)) selected = locator = candid = ''
  render()
  saveView(deliberate)
}
function renderCatalog() {
  const el = get('catalog')
  if (tab === 'map') {
    el.replaceChildren()
    return
  }
  const onlySaved = tab === 'saved'
  const list = entries(onlySaved)
  const total = onlySaved
    ? state.events.filter((e) => saved.includes(e.name)).length
    : state.events.length
  const mapped = list.filter((e) => e.directions.length).length
  const empty = filters.miss
    ? 'No matching events at this time. The name was not saved. Enter a new name or clear the filters.'
    : onlySaved && !total
      ? 'No saved events at this time. Use the bookmark in Event details to save a case.'
      : 'No matching events at this time.'
  const focus = el.contains(document.activeElement) ? focusToken() : undefined
  el.innerHTML = `<div class="catalogBody"><div class="catalogHead"><h2>${onlySaved ? 'Saved' : 'Events'}</h2>
    <span>${state.mode === 'synthetic' ? 'Received by' : 'Cutoff'} ${date(state.at)} · ${state.mode === 'synthetic' ? clock(state.at) : preciseClock(state.at, state.ns)} UTC</span></div>
    <section aria-label="Event results"><p role="status">${list.length} of ${total} shown · ${mapped} mapped · ${list.length - mapped} unmapped</p>
    ${list.length ? listing(list, selected) : `<p class="empty">${empty}</p>`}</section>
    ${filterForm(state, filters)}</div>`
  bindFilters(applyFilters)
  focusControl(focus)
}
get('catalog').addEventListener('focusin', () => timeline.pause())
function hideResults() {
  results.hidden = true
  results.replaceChildren()
  activeResult = -1
  search.setAttribute('aria-expanded', 'false')
  search.removeAttribute('aria-activedescendant')
  get('searchBox').classList.remove('show')
}
function showResults() {
  if (!state) return
  results.hidden = false
  search.setAttribute('aria-expanded', 'true')
  const list = entries(tab === 'saved')
  if (activeResult >= list.length) activeResult = -1
  results.innerHTML = listing(list, selected, activeResult) || '<p>No matching events at this time.</p>'
  if (activeResult >= 0) search.setAttribute('aria-activedescendant', 'result-' + activeResult)
  else search.removeAttribute('aria-activedescendant')
}
get('searchBox').addEventListener('focusout', (e) => {
  const next = e.relatedTarget
  if (results.hidden || !(next instanceof Element) || get('searchBox').contains(next)) return
  // On narrow screens the open search sits above the other header controls.
  hideResults()
  saveView(false, focusToken(next))
})
function choose(name: string, isSample = false, position = '') {
  if (modal.open) clearDialog()
  fromSaved = tab === 'saved'
  locator = position
  timeline.pause()
  selected = isSample ? '' : name
  simulated = isSample ? name : ''
  candid = ''
  open = true
  expanded = false
  search.blur()
  hideResults()
  setTab('map')
  render(true)
  focusMarker()
  const event = current()
  if (event && !event.position && !position && event.directions.length > 1)
    pickPosition(event.directions.map((position) => ({ event, position })))
}
function focusMarker(fallback: 'row' | 'map' = 'row') {
  const canFocusMap = !selected || fallback === 'map'
  if (
    atlas.active &&
    get('atlasPlot').getClientRects().length &&
    (canFocusMap || get('atlasSymbols').querySelector('[aria-pressed=true]'))
  ) {
    atlas.focus()
    return
  }
  const el = document.querySelector<HTMLElement>('.marker.active')
  if (el?.getClientRects().length) el.focus({ preventScroll: true })
  else if (!aside.hidden)
    aside.querySelector<HTMLElement>(small.matches ? '.summary' : '[data-act="bookmark"]')?.focus()
  else if (canFocusMap && get('points').getClientRects().length)
    get('map').focus({ preventScroll: true })
  else {
    // A missing chart, hidden layer or unlocated case has no focusable mark.
    setTab(fromSaved && saved.includes(selected) ? 'saved' : 'events')
    const row = get('catalog').querySelector<HTMLElement>('[aria-current=true]')
    ;(row ?? document.querySelector<HTMLElement>('nav [aria-current]'))?.focus()
  }
}
search.onfocus = () => {
  timeline.pause()
  showResults()
}
search.oninput = () => {
  const raw = search.value
  applyFilters({ ...filters, q: raw.trim(), miss: false }, false)
  search.value = raw
}
search.onkeydown = (e) => {
  const list = entries(tab === 'saved')
  if (['ArrowDown', 'ArrowUp'].includes(e.key) && list.length) {
    e.preventDefault()
    activeResult = (activeResult + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length
    showResults()
  }
  if (e.key === 'Enter' && list.length) {
    e.preventDefault()
    saveView()
    choose(list[Math.max(0, activeResult)].name)
    saveView(true)
  }
}

function menuTrigger(id: string) {
  return document.querySelector<HTMLElement>('[data-act="' + (id === 'speeds' ? 'speed' : id) + '"]')
}
function popup(id: string) {
  const hidden = get(id).hidden
  closeMenus()
  if (hidden) {
    get(id).hidden = false
    menuTrigger(id)?.setAttribute('aria-expanded', 'true')
    if (id === 'speeds') get(id).querySelector<HTMLElement>('button')?.focus()
  }
}
function closeMenus() {
  for (const id of ['layers', 'settings', 'speeds']) {
    get(id).hidden = true
    menuTrigger(id)?.setAttribute('aria-expanded', 'false')
  }
}
function dialog(title: string, html: string, kind = '') {
  timeline.pause()
  if (!modal.open) lastFocus = document.activeElement as HTMLElement
  modal.dataset.kind = kind
  modal.innerHTML = `<div class="dialogHead"><h2 id="modalHeading">${esc(title)}</h2>${btn('dismiss', 'Close dialog', 'close')}</div>${html}`
  if (!modal.open) {
    modal.showModal()
    modal.scrollTop = 0
  }
}
modal.addEventListener('close', () => {
  if (modal.open) return
  const deliberate = !!modal.dataset.kind
  clearDialog()
  if (deliberate) saveView()
  if (navigating) return
  // Native dismissal can restore focus before this event is dispatched.
  if (document.activeElement && document.activeElement !== document.body) return
  if (lastFocus?.isConnected) lastFocus.focus({ preventScroll: true })
  else focusMarker()
})
modal.addEventListener('click', (e) => {
  if (
    e.target === modal &&
    !(
      e.clientX >= modal.getBoundingClientRect().left &&
      e.clientX <= modal.getBoundingClientRect().right &&
      e.clientY >= modal.getBoundingClientRect().top &&
      e.clientY <= modal.getBoundingClientRect().bottom
    )
  )
    modal.close()
})
function openEvidence() {
  const { e, obs } = selection()
  if (e) dialog(e.name + ' · Evidence', evidence(e, obs), 'evidence')
}
function openImage(index: number) {
  const obs = selection().obs
  if (!obs?.cutouts[index]) return
  dialog(
    'Image comparison',
    comparison(obs, index) +
      '<p><button class="link" data-act="evidence">View light curve and evidence</button></p>',
    'image',
  )
  modal.querySelector<HTMLElement>('.tabs [aria-pressed=true]')?.focus()
}
function openTime() {
  const exposure = state.observed !== undefined
  const str = (at: number) => new Date(at).toISOString().slice(0, 23)
  const end = exposure ? state.at : state.end
  dialog(
    exposure ? 'Observation time' : 'Replay time',
    `<label class="goto">Date and time · UTC<input id="utc" type="datetime-local" step="0.001" value="${str(displayedTime(state))}" min="${str(state.start)}" max="${str(end)}"></label>
 ${displayedNs(state) ? `<p>Exact cursor · ${preciseClock(displayedTime(state), displayedNs(state))} UTC. Manual seeks use milliseconds.</p>` : ''}
 <div class="choices"><button data-act="go">Go to time</button><button data-jump="${end}" data-ns="${exposure ? state.ns : 0}">${date(end, false)} · ${exposure && state.ns ? preciseClock(end, state.ns) : clock(end)} UTC</button></div>
 <h3>Time window</h3><div class="choices"><button data-act="zoomTimeIn">Zoom in</button><button data-act="zoomTimeOut">Zoom out</button><button data-act="reset">Reset demo</button></div>
 <p>Use ← and → on the ruler to move a minute. Hold Shift to step an hour. Use + or − to zoom.</p>`,
  )
}
const replayModes = {
  'rust-irsa': [
    'Rust replay · IRSA cutouts',
    'ZTF measurements come from Fink. The replay shows cutouts only after checking local IRSA packets against independent native pixel digests. Each preview uses its own stretch.',
  ],
  'rust-ztf': [
    'Rust replay · Local ZTF previews',
    'The Rust evidence service pairs each observation with local ZTF images from Fink. Missing or mismatched images stay unavailable.',
  ],
  'rust-two-epochs': [
    'Rust replay · Two epochs',
    'The Rust evidence service uses frozen records and synthetic test images. Image delivery is independent of the measurement.',
  ],
  'rust-pilot': [
    'Rust replay · Pilot',
    'The Rust evidence service uses frozen records. This pilot has no verified image pixels.',
  ],
} as const

function about() {
  const reports = state.events.flatMap((e) => e.reports)
  const optical = observation()
  const [source, description] = replayModes[state.source]
  dialog(
    state.mode === 'synthetic' ? source : policyFor(state.mode, state.clock)!.label,
    `<p>${state.mode === 'synthetic' ? description + ' Delivery times are simulated. Historical availability and discovery priority remain unknown.' : policyFor(state.mode, state.clock)!.note}</p>
 <p>The sky shows directions from Earth, north up and east left. Stars and dust are illustrative.${state.markers.length ? ' Sample markers are fictional and excluded from the evidence.' : ''}</p>
 <h3>Sources available at this time</h3><div class="choices">${reports.map((r) => external(r.url, 'GCN ' + r.circularId)).join(' ')} ${optical ? external(optical.url, 'ZTF via Fink') : ''}${!reports.length && !optical ? 'No reports yet.' : ''}</div>
 <p>External archives can contain later revisions. The position comparison is geometric. Image pixels have no verified sky registration.</p>
 <div class="choices"><button data-act="time">Go to time</button><button data-act="reset">Reset demo</button></div>`,
  )
}
function reset() {
  history.replaceState(null, '', location.pathname)
  navigate()
}
function closeDetails() {
  if (expanded && small.matches) expanded = false
  else open = false
  render()
  focusMarker()
}
const actions: Record<string, () => void> = {
  search: () => {
    get('searchBox').classList.add('show')
    search.focus()
    showResults()
  },
  play: () => timeline.toggle(),
  skip: () => timeline.change('next', true),
  mode: choosePolicy,
  knowledge: () => timeline.request({ at: state.at, ns: state.ns }),
  exposure: () =>
    timeline.request({
      at: state.at,
      ns: state.ns,
      observed: state.observed ?? 'latest',
      observedNs: state.observedNs,
    }),
  prev: () => timeline.change('prev'),
  next: () => timeline.change('next'),
  speed: () => popup('speeds'),
  layers: () => popup('layers'),
  settings: () => popup('settings'),
  reset,
  about,
  time: openTime,
  close: closeDetails,
  evidence: openEvidence,
  go: () => {
    const input = get<HTMLInputElement>('utc')
    if (input.value && input.reportValidity()) timeline.jump(input.valueAsNumber)
  },
  zoomTimeIn: () => {
    timeline.zoom(0.5)
    modal.close()
  },
  zoomTimeOut: () => {
    timeline.zoom(2)
    modal.close()
  },
  plus: () => sky.stepZoom(false),
  minus: () => sky.stepZoom(true),
  recenter: () => sky.recenter(),
  whole: () => sky.overview(),
  atlas: showAtlas,
  atlasIn: () => atlas.zoom(2),
  atlasOut: () => atlas.zoom(0.5),
  atlasReset: () => atlas.reset(),
  returnSky: () => {
    leaveAtlas()
    render(true)
    focusMarker()
  },
  fitComparison: () => {
    get<HTMLDetailsElement>('fieldControls').open = false
    sky.fitField(true)
    get('map').focus()
  },
  field: () => {
    if (atlas.active) leaveAtlas(true)
    expanded = false
    render()
    sky.field()
    get('map').focus()
  },
  map: () => setTab('map'),
  events: () => setTab('events'),
  saved: () => setTab('saved'),
  dismiss: () => modal.close(),
  sheet: () => {
    const wasVisible = !!document.querySelector('.marker.active')
    expanded = !expanded
    aside.scrollTop = 0
    render()
    if (expanded && wasVisible) sky.keepSelectionVisible()
    aside.querySelector<HTMLElement>('.summary')?.focus()
  },
  bookmark: () => {
    saved = saved.includes(selected) ? saved.filter((s) => s !== selected) : [...saved, selected]
    storage('saved', JSON.stringify(saved))
    render()
    aside.querySelector<HTMLElement>('[data-act="bookmark"]')?.focus()
  },
}
document.addEventListener('click', (e) => {
  const target = e.target as Element
  const el = target.closest<HTMLElement>('button,[data-point]')
  const d = el?.dataset
  if (d?.act === 'retry') {
    if (navigating) navigate()
    else if (failedMove) timeline.request(failedMove)
    return
  }
  if ((!state || navigating) && d?.act !== 'reset') return
  if (!target.closest('#searchBox') && d?.act !== 'search') hideResults()
  if (!target.closest('.menu') && !['layers', 'settings', 'speed'].includes(d?.act ?? '')) closeMenus()
  if (!d) return
  if (d.act === 'reset') {
    reset()
    return
  }
  if (d.act === 'about' || d.act === 'time') closeMenus()
  const deliberate =
    !!(d.event || d.sample || d.image !== undefined || d.point) ||
    ['map', 'events', 'saved', 'atlas', 'returnSky', 'field', 'whole', 'evidence'].includes(d.act ?? '')
  if (deliberate) saveView(false, focusToken(el))
  if (d.act) actions[d.act]?.()
  if (d.policy !== undefined) changePolicy(policies[Number(d.policy)])
  if (el?.id === 'noMatches') get('eventQuery').focus()
  if (d.event) choose(d.event, false, d.locator)
  if (d.sample) choose(d.sample, true)
  if (d.jump) {
    if (target.closest('article')) timeline.request({ at: Number(d.jump) })
    else timeline.jump(Number(d.jump), undefined, false, false, Number(d.ns ?? 0))
  }
  if (d.speed) {
    timeline.setSpeed(Number(d.speed))
    closeMenus()
    menuTrigger('speeds')?.focus()
  }
  if (d.image !== undefined) openImage(Number(d.image))
  if (d.point) {
    const top = modal.scrollTop
    candid = d.point
    render()
    // Changing the observation replaces both Evidence triggers in the details panel.
    if (lastFocus?.dataset.act === 'evidence') {
      const section = lastFocus.closest('dt') ? 'dt' : '.sources'
      lastFocus = aside.querySelector(`${section} [data-act="evidence"]`)
    }
    openEvidence()
    modal.querySelector<HTMLElement>('.choices [aria-pressed=true]')?.focus({ preventScroll: true })
    modal.scrollTop = top
  }
  if (deliberate) saveView(true)
  else if (['sheet', 'close', 'plus', 'minus', 'recenter', 'fitComparison'].includes(d.act ?? ''))
    saveView()
  if (target.closest('#settings') && d.act) closeMenus()
})
document.addEventListener('keydown', (e) => {
  const target = e.target as Element
  if (target.matches('g[data-point]') && (e.key === 'Enter' || e.key === ' ')) {
    e.preventDefault()
    target.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    return
  }
  if (modal.open || !state || navigating) return
  if (e.key === 'Escape') {
    if (!results.hidden) {
      // The search input otherwise clears its text after the popup has closed.
      e.preventDefault()
      hideResults()
      search.blur()
      if (tab === 'map') focusMarker()
      else document.querySelector<HTMLElement>('nav [aria-current]')?.focus()
      saveView()
      return
    }
    const menu = ['settings', 'layers', 'speeds'].find((k) => !get(k).hidden)
    if (menu) {
      closeMenus()
      menuTrigger(menu)?.focus()
      return
    }
    const field = get<HTMLDetailsElement>('fieldControls')
    if (field.open) {
      field.open = false
      field.querySelector('summary')?.focus()
      return
    }
    if (tab !== 'map') {
      setTab('map')
      focusMarker('map')
      saveView()
      return
    }
    closeDetails()
    saveView()
  }
  if (e.code === 'Space' && !target.closest('input,button,select,a,textarea,summary,[role=slider]')) {
    e.preventDefault()
    timeline.toggle()
  }
})
get('skipGaps').onchange = () => timeline.pause()
window.addEventListener('popstate', navigate)
navigate()
