import './style.css'
import type { Snapshot } from '../core/view'
import { SkyMap } from './map'
import { Timeline } from './timeline'
import { comparison, details, evidence } from './details'
import { get, btn, esc, icon, clock, date, external, storage } from './ui'

get('actions').innerHTML =
  btn('search', 'Search', 'search') + btn('settings', 'Settings', 'settings', 27)
get('glass').innerHTML = icon('search', 23)
const search = get<HTMLInputElement>('search'),
  results = get('results')
const modal = get<HTMLDialogElement>('modal')
const aside = get('details')
const sky = new SkyMap()
const timeline = new Timeline(load)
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
let generation = 0,
  controller: AbortController | undefined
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
  modal.replaceChildren()
}

async function load(at?: number, step?: 'next' | 'prev', active = () => true) {
  const id = ++generation
  controller?.abort()
  controller = new AbortController()
  clearDialog()
  try {
    const args = at === undefined ? '' : '?at=' + Math.round(at) + (step ? '&step=' + step : '')
    const res = await fetch('/api/view' + args, { signal: controller.signal, cache: 'no-store' })
    if (!res.ok) throw Error('Replay unavailable')
    const data: Snapshot = await res.json()
    if (id !== generation || !active()) return
    // A user can reopen evidence while this request is in flight.
    clearDialog()
    const old = state?.milestones.length
    if (at === undefined) timeline.reset(data)
    if (state && data.at < state.at) {
      search.value = ''
      hideResults()
      activeResult = -1
      if (!data.events.some((e) => e.detections.some((d) => d.candid === candid))) candid = ''
      aside.scrollTop = 0
    }
    state = data
    if (!current() && !sample()) {
      selected = state.events[0]?.name ?? ''
      simulated = ''
      expanded = false
    }
    get('fault').hidden = true
    if (old !== state.milestones.length)
      get('announcer').textContent = state.milestones.at(-1)?.label ?? 'No reports at this time'
    timeline.update(data)
    render()
  } catch {
    if (id !== generation || !active()) return
    timeline.pause()
    if (state) timeline.update(state)
    get('fault').hidden = false
  }
}

function render(select = false) {
  const e = current(),
    m = sample(),
    obs = observation()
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
  sky.update(state, e, m, obs, select)
  renderCatalog()
  if (!results.hidden) showResults()
}

function setTab(name: string) {
  tab = name
  document.querySelectorAll<HTMLButtonElement>('nav button').forEach((b) => {
    if (b.dataset.act === name) b.setAttribute('aria-current', 'page')
    else b.removeAttribute('aria-current')
  })
  const mapActive = name === 'map'
  get('catalog').hidden = mapActive
  get('map').tabIndex = mapActive ? 0 : -1
  for (const id of ['points', 'tools', 'layers']) get(id).inert = !mapActive
  if (name !== 'map') timeline.pause()
  render()
}
function entries(onlySaved = false) {
  const text = search.value.toLowerCase().trim()
  return state.events.filter(
    (e) =>
      (!onlySaved || saved.includes(e.name)) &&
      [
        e.name,
        ...e.detections.map((d) => d.objectId),
        ...e.reports.map((r) => r.mention?.objectId || ''),
      ].some((s) => s.toLowerCase().includes(text)),
  )
}
function listing(onlySaved = false, autocomplete = false) {
  const list = entries(onlySaved)
  if (!list.length)
    return `<p class="empty">${onlySaved && !search.value ? 'No saved events at this time. Use the bookmark in Event details to save a case.' : 'No matching events at this time.'}</p>`
  return list
    .map((e, i) => {
      const aliases = new Set(
        [...e.detections.map((d) => d.objectId), ...e.reports.map((r) => r.mention?.objectId)].filter(
          Boolean,
        ),
      )
      return `<button data-event="${esc(e.name)}" ${autocomplete ? `id="result-${i}" role="option" aria-selected="${activeResult === i}"` : ''}>
  <b>${esc(e.name)}</b> ${esc([...aliases].join(', '))}
  <small>${esc(e.mission)} · ${esc(e.type)}${e.position ? '' : ' · No position'}</small></button>`
    })
    .join('')
}
function renderCatalog() {
  const el = get('catalog')
  if (tab === 'map') {
    el.replaceChildren()
    return
  }
  const html = `<h2>${tab === 'events' ? 'Events' : 'Saved'}</h2><p>${date(state.at)} · ${clock(state.at)} UTC</p>${listing(tab === 'saved')}
 <button class="link" data-act="search">Find an event</button>`
  if (el.innerHTML !== html) el.innerHTML = html
}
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
  results.innerHTML = listing(false, true)
  if (activeResult >= 0) search.setAttribute('aria-activedescendant', 'result-' + activeResult)
  else search.removeAttribute('aria-activedescendant')
}
function choose(name: string, isSample = false) {
  timeline.pause()
  selected = isSample ? '' : name
  simulated = isSample ? name : ''
  candid = ''
  open = true
  expanded = false
  search.value = ''
  search.blur()
  hideResults()
  setTab('map')
  render(true)
  focusMarker()
}
function focusMarker() {
  const el = document.querySelector<HTMLElement>('.marker.active')
  ;(el ?? get('map')).focus({ preventScroll: true })
}
search.onfocus = () => {
  timeline.pause()
  showResults()
}
search.oninput = () => {
  activeResult = -1
  showResults()
  renderCatalog()
}
search.onkeydown = (e) => {
  const list = entries()
  if (['ArrowDown', 'ArrowUp'].includes(e.key) && list.length) {
    e.preventDefault()
    activeResult = (activeResult + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length
    showResults()
  }
  if (e.key === 'Enter' && list.length) {
    e.preventDefault()
    choose(list[Math.max(0, activeResult)].name)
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
  modal.replaceChildren()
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
  const e = current()
  if (e) dialog(e.name + ' · Evidence', evidence(e, observation()), 'evidence')
}
function openTime() {
  const str = (at: number) => new Date(at).toISOString().slice(0, 16)
  dialog(
    'Replay time',
    `<label class="goto">Date and time · UTC<input id="utc" type="datetime-local" value="${str(state.at)}" min="${str(state.start)}" max="${str(state.end)}"></label>
 <div class="choices"><button data-act="go">Go to time</button><button data-jump="${state.end}">${date(state.end, false)} · ${clock(state.end)} UTC</button></div>
 <h3>Time window</h3><div class="choices"><button data-act="zoomTimeIn">Zoom in</button><button data-act="zoomTimeOut">Zoom out</button><button data-act="reset">Reset demo</button></div>
 <p>Use ← and → on the ruler to move a minute. Hold Shift to step an hour. Use + or − to zoom.</p>`,
  )
}
function about() {
  const reports = state.events.flatMap((e) => e.reports)
  const optical = observation()
  dialog(
    'Demo replay',
    `<p>Historical measurements arrive on a simulated schedule. The early optical delivery is a demonstration. It cannot establish when those data became public or who made a discovery first.</p>
 <p>The sky shows directions from Earth, north up and east left. Stars and dust are illustrative. Sample markers are fictional and excluded from the evidence.</p>
 <h3>Sources available at this time</h3><div class="choices">${reports.map((r) => external(r.url, 'GCN ' + r.circularId)).join(' ')} ${optical ? external(optical.url, 'ZTF via Fink') : ''}${!reports.length && !optical ? 'No reports yet.' : ''}</div>
 <p>External archives can contain later revisions. The position comparison is geometric. Image pixels have no verified sky registration.</p>
 <div class="choices"><button data-act="time">Go to time</button><button data-act="reset">Reset demo</button></div>`,
  )
}
function reset() {
  timeline.pause()
  closeMenus()
  hideResults()
  search.value = ''
  selected = simulated = candid = ''
  expanded = false
  open = true
  sky.reset()
  if (state) setTab('map')
  void load()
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
  plus: () => sky.zoom(1 / 1.45),
  minus: () => sky.zoom(1.45),
  recenter: () => sky.recenter(),
  whole: () => sky.overview(),
  field: () => {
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
  if (!target.closest('#searchBox') && d?.act !== 'search') hideResults()
  if (!target.closest('.menu') && !['layers', 'settings', 'speed'].includes(d?.act ?? '')) closeMenus()
  if (!d) return
  if (d.act === 'reset') {
    reset()
    return
  }
  if (d.act === 'about' || d.act === 'time') closeMenus()
  if (!state) return
  if (d.act) actions[d.act]?.()
  if (d.event) choose(d.event)
  if (d.sample) choose(d.sample, true)
  if (d.jump) timeline.jump(Number(d.jump))
  if (d.speed) {
    timeline.setSpeed(Number(d.speed))
    closeMenus()
    menuTrigger('speeds')?.focus()
  }
  if (d.image !== undefined && observation()) {
    dialog(
      'Image comparison',
      comparison(observation()!, Number(d.image)) +
        '<p><button class="link" data-act="evidence">View light curve and evidence</button></p>',
      'image',
    )
    modal.querySelector<HTMLElement>('.tabs [aria-pressed=true]')?.focus()
  }
  if (d.point) {
    const top = modal.scrollTop
    candid = d.point
    render()
    openEvidence()
    modal.querySelector<HTMLElement>('.choices [aria-pressed=true]')?.focus({ preventScroll: true })
    modal.scrollTop = top
  }
  if (target.closest('#settings') && d.act) closeMenus()
})
document.addEventListener('keydown', (e) => {
  const target = e.target as Element
  if (target.matches('g[data-point]') && (e.key === 'Enter' || e.key === ' ')) {
    e.preventDefault()
    target.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    return
  }
  if (modal.open || !state) return
  if (e.key === 'Escape') {
    if (!results.hidden) {
      hideResults()
      search.blur()
      if (tab === 'map') get('map').focus()
      else document.querySelector<HTMLElement>('nav [aria-current]')?.focus()
      return
    }
    const menu = ['settings', 'layers', 'speeds'].find((k) => !get(k).hidden)
    if (menu) {
      closeMenus()
      menuTrigger(menu)?.focus()
      return
    }
    if (tab !== 'map') {
      setTab('map')
      focusMarker()
      return
    }
    closeDetails()
  }
  if (e.code === 'Space' && !target.closest('input,button,select,a,textarea,[role=slider]')) {
    e.preventDefault()
    timeline.toggle()
  }
})
void load()
