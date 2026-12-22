import type { Received } from './workspace'
import { changeView, el, link, options, restoreControl, utc } from './workspace-dom'
import { states } from './workspace-decision'

const fields = ['name', 'from', 'until', 'instrument', 'status']
const modes = {
  received: 'strict-received',
  public: 'strict-public',
  archive: 'reconstruction',
} as const
export function reportMode(query: URLSearchParams) {
  const key = query.get('clock') ?? 'received'
  return key === 'received' || key === 'public' || key === 'archive' ? modes[key] : undefined
}

export function timeScope(query: URLSearchParams) {
  const scoped = new URLSearchParams()
  for (const [key, value] of query) if (key === 'at' || key === 'clock') scoped.set(key, value)
  return scoped
}
export type Display = {
  query: URLSearchParams
  pin?: string
  latest: boolean
  hideMap: boolean
}

// Keep the existing opaque routes, including exact Fink and passage selectors.
// Strip only known display options. An invalid scope must never open latest.
export function readDisplay(fragment: string) {
  const query = new URLSearchParams()
  let pin: string | undefined
  let hideMap = false
  const route = fragment
    .split('&')
    .filter((part) => {
      const key = part.split('=')[0]
      if (
        !pin &&
        /^lookup=[0-9a-f]{32}\/[0-9a-f]{64}\/[0-9a-f]{32}\/\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d{1,9})?Z$/.test(
          part,
        )
      ) {
        pin = part.slice('lookup='.length)
        return false
      }
      if (part === 'map=off' && !hideMap) {
        hideMap = true
        return false
      }
      if (key !== 'at' && key !== 'clock' && !fields.includes(key)) return true
      if (query.has(key)) return true
      const value = new URLSearchParams(part).get(key)
      if (!value) return true
      query.set(key, value)
      return false
    })
    .join('&')
  return { route, query, pin, hideMap }
}

function timeInput(value: string) {
  const input = el('input')
  input.type = 'text'
  input.value = value
  input.placeholder = 'YYYY-MM-DD'
  input.maxLength = 64
  input.spellcheck = false
  input.addEventListener('input', () => input.setCustomValidity(''))
  return input
}

// Preserve the selected clock's full fractional precision. A date alone
// selects the whole UTC day when used as both range endpoints.
function instant(input: HTMLInputElement, end = false) {
  let text = input.value.trim().replace(' ', 'T').replace(/Z$/, '')
  const dayEnd = end && text.length === 10
  if (text.length === 10) text += 'T00:00:00'
  if (text.length === 16) text += ':00'
  const whole = text.slice(0, 19)
  // Date has no leap seconds. Validate the civil day here and let the
  // pinned Rust conversion check the exact UTC instant, including :60.
  const civil = whole.replace(/T23:59:60$/, 'T23:59:59')
  const date = new Date(civil + 'Z')
  if (
    !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d{1,9})?$/.test(text) ||
    !Number.isFinite(date.getTime()) ||
    date.toISOString().slice(0, 19) !== civil
  ) {
    input.setCustomValidity('Enter a UTC date or timestamp, for example 2026-03-22T08:01:00Z.')
    input.reportValidity()
    return
  }
  if (dayEnd) return text.slice(0, 10)
  const fraction = text.slice(20).replace(/0+$/, '')
  return whole + (fraction ? '.' + fraction.padEnd(Math.ceil(fraction.length / 3) * 3, '0') : '') + 'Z'
}

function labelled(name: string, field: HTMLElement) {
  const label = el('label', name)
  label.append(field)
  return label
}

export function clock(snapshot: Received, event?: string, savedAt?: string | null) {
  const { cases, display, revision } = snapshot
  const editor = el('details', '', 'event-clock')
  const label = {
    'strict-received': savedAt !== undefined ? 'Report cutoff · ' : 'Received by ',
    'strict-public': 'Public by ',
    reconstruction: 'Archive reconstruction · ',
  }[cases.mode]
  const summary = el('summary', label + utc(cases.cutoff))
  if (savedAt) summary.append(el('small', 'Fink received · ' + utc(savedAt)))
  restoreControl('cutoff', summary)
  const form = el('form')
  const mode = el('select')
  mode.add(new Option('Strict received', 'received'))
  mode.add(new Option('Strict public', 'public'))
  mode.add(new Option('Archive reconstruction', 'archive'))
  mode.value = display.query.get('clock') ?? 'received'
  const input = timeInput(cases.cutoff)
  input.required = true
  const apply = el('button', 'View reports')
  form.append(labelled('Replay mode', mode), labelled('Report cutoff · UTC', input), apply)
  form.addEventListener('submit', (e) => {
    e.preventDefault()
    const at = instant(input)
    if (!at) return
    // Refit from this prefix alone. A prior search or lookup could itself
    // name a future-only object or instrument.
    const query = new URLSearchParams({ at })
    if (mode.value !== 'received') query.set('clock', mode.value)
    changeView(
      '#revision=' +
        revision +
        options({ ...display, query }) +
        (event && !display.pin && reportMode(query) === cases.mode ? '&event=' + event : ''),
      'cutoff',
    )
    editor.open = false
  })
  editor.append(
    summary,
    form,
    el(
      'small',
      'Changing time clears filters and any Fink selection. UTC conversion · ' + snapshot.timeVersion,
    ),
  )
  editor.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && editor.open) {
      event.stopPropagation()
      editor.open = false
      summary.focus()
    }
  })
  return editor
}

export function filters(snapshot: Received, base: string, signal: AbortSignal) {
  const { display } = snapshot
  const { query } = display
  const form = el('form', '', 'event-filters')
  form.setAttribute('role', 'search')
  const name = el('input')
  name.type = 'search'
  name.placeholder = 'Event or object'
  name.maxLength = 128
  name.spellcheck = false
  name.addEventListener('input', () => name.setCustomValidity(''))
  name.value = query.get('name') ?? ''
  const from = timeInput(query.get('from') ?? '')
  const until = timeInput(query.get('until') ?? '')
  const range = [from, until]
  for (const field of range) field.addEventListener('input', () => until.setCustomValidity(''))
  function menu(label: string, key: string, entries: [string, string][]) {
    const field = el('select')
    field.setAttribute('aria-label', label)
    field.add(new Option('All', ''))
    for (const [value, text] of entries) field.add(new Option(text, value))
    const current = query.get(key)
    if (current && !entries.some(([v]) => v === current))
      field.add(new Option(current + ' · No matches', current))
    field.value = current ?? ''
    return { field, label: labelled(label, field) }
  }
  const instrument = menu(
    'Instrument',
    'instrument',
    snapshot.eventIndex.instruments.map((n) => [n, n]),
  )
  const status = menu('Status', 'status', [
    ['current', 'Active'],
    ['historical', 'Historical'],
    ['unassessed', 'Unassessed'],
    ...Object.entries(states),
  ])
  const apply = el('button', 'Apply')
  restoreControl('filters', apply)
  const clear = timeScope(query)
  const href = (query: URLSearchParams) => base + options({ ...display, query })
  const more = el('details')
  const extra = el('div', '', 'filter-options')
  const count = fields.filter((key) => key !== 'name' && query.has(key)).length
  extra.append(
    instrument.label,
    status.label,
    labelled('Opened from · UTC', from),
    labelled('Through · UTC', until),
  )
  more.append(el('summary', count ? 'Filters (' + count + ')' : 'Filters'), extra)
  const wide = matchMedia('(min-width: 951px)')
  more.open = Boolean(count) || wide.matches
  wide.addEventListener(
    'change',
    () => {
      if (wide.matches) more.open = true
    },
    { signal },
  )
  form.append(labelled('Name or alias', name), more, apply, link('Clear', href(clear)))
  form.addEventListener('submit', (event) => {
    event.preventDefault()
    if (new TextEncoder().encode(name.value.trim()).length > 128) {
      name.setCustomValidity('Use a shorter name or alias.')
      name.reportValidity()
      return
    }
    const next = new URLSearchParams(clear)
    const lower = from.value.trim() ? instant(from) : ''
    const upper = until.value.trim() ? instant(until, true) : ''
    if (lower === undefined || upper === undefined) return
    if (
      lower &&
      upper &&
      (upper.length === 10 ? lower.slice(0, 10) > upper : lower.slice(0, -1) > upper.slice(0, -1))
    ) {
      until.setCustomValidity('The end must be at or after the start.')
      until.reportValidity()
      return
    }
    const values = [name.value.trim(), lower, upper, instrument.field.value, status.field.value]
    values.forEach((value, i) => {
      if (value) next.set(fields[i], value)
    })
    changeView(href(next), 'filters')
  })
  return form
}
