import type { CaseView, Snapshot } from '../core/view'
import { clock, date, esc, get, icon } from './ui'

const labels = {
  proposed: 'Proposed',
  supported: 'Supported',
  unassessed: 'No candidate',
}
type Status = keyof typeof labels
export interface Filters {
  q: string
  miss?: boolean
  sensor: string
  status: string
  from?: number
  until?: number
}
export const allEvents: Filters = { q: '', sensor: '', status: '' }

function aliases(event: CaseView) {
  return [
    ...new Set([
      ...event.detections.map((d) => d.objectId),
      ...event.reports.flatMap((r) => (r.mention ? [r.mention.objectId] : [])),
    ]),
  ]
}

function statuses(event: CaseView): Status[] {
  return event.detections.length
    ? [...new Set(event.detections.map((d) => d.assessment))]
    : ['unassessed']
}

export function matches(event: CaseView, filters: Filters) {
  const { from, until, sensor, status } = filters
  if (
    filters.miss ||
    (from !== undefined && event.openedAt < from) ||
    (until !== undefined && event.openedAt > until) ||
    (sensor && !event.instruments.includes(sensor)) ||
    (status && !statuses(event).some((s) => s === status))
  )
    return false
  const query = filters.q.trim().toLowerCase()
  const contains = (name: string) => name.toLowerCase().includes(query)
  if (contains(event.name)) return true
  // A different counterpart on this case cannot supply the requested assessment.
  if (status && status !== 'unassessed')
    return event.detections.some((d) => d.assessment === status && contains(d.objectId))
  return aliases(event).some(contains)
}

const fields = ['q', 'miss', 'sensor', 'status', 'from', 'until'] as const
export function filterCount(filters: Filters) {
  return fields.filter((key) => filters[key]).length
}
export function saveFilters(link: URLSearchParams, filters: Filters, events: CaseView[]) {
  for (const key of fields) {
    const value = filters[key]
    if (!value) continue
    // Preserve the empty result without publishing an unknown name.
    if (
      key === 'miss' ||
      (key === 'q' && !events.some((e) => matches(e, { ...allEvents, q: filters.q })))
    )
      link.set('miss', '1')
    else link.set(key, String(value))
  }
}

export function readFilters(link: URLSearchParams, snapshot: Snapshot): Filters | undefined {
  const { events, start, at } = snapshot
  const q = link.get('q') ?? ''
  const miss = link.has('miss')
  const sensor = link.get('sensor') ?? ''
  const status = link.get('status') ?? ''
  const bound = (key: string) => {
    const raw = link.get(key)
    if (raw !== null) return /^\d{13}$/.test(raw) ? Number(raw) : NaN
  }
  const from = bound('from'),
    until = bound('until')
  if (
    fields.some((key) => link.getAll(key).length > 1) ||
    (miss && (link.get('miss') !== '1' || link.has('q'))) ||
    [from, until].some((t) => t !== undefined && (!Number.isSafeInteger(t) || t < start || t > at)) ||
    (from !== undefined && until !== undefined && from > until) ||
    (sensor && !events.some((e) => e.instruments.includes(sensor))) ||
    (status && !events.some((e) => statuses(e).some((s) => s === status))) ||
    (q && (q.length > 128 || q !== q.trim() || !events.some((e) => matches(e, { ...allEvents, q }))))
  )
    return
  return { q, miss, sensor, status, from, until }
}

export function listing(list: CaseView[], selected: string, activeResult?: number) {
  return list
    .map((e, i) => {
      const alias = aliases(e).join(', ')
      const summary =
        e.unmappedReason ??
        (e.directions.length > 1 && !e.position ? 'Choose a position on the whole sky' : '')
      const title = `<b>${esc(e.name)}</b>${alias ? ` <span>${esc(alias)}</span>` : ''}`
      const subtitle = `<small class="caseMission">${esc(e.mission)} · ${esc(e.type)}</small>`
      if (activeResult !== undefined)
        return `<button data-event="${esc(e.name)}" id="result-${i}" role="option" aria-selected="${activeResult === i}">${title}${subtitle}${esc(summary)}</button>`
      return `<button data-event="${esc(e.name)}" ${selected === e.name ? 'aria-current="true"' : ''}>
      <span class="caseTitle">${title}</span>
      <span class="caseStatus">${statuses(e)
        .map((s) => labels[s])
        .join(' · ')}</span>
      <small>${esc(e.instruments.join(' · '))}</small>
      <small>Opened ${date(e.openedAt)} · ${clock(e.openedAt, true)} UTC</small>
      ${subtitle}
      ${summary ? `<small class="caseReason">${esc(summary)}</small>` : ''}
      ${icon('down', 18)}
    </button>`
    })
    .join('')
}

const timeValue = (t?: number) => (t === undefined ? '' : new Date(t).toISOString().slice(0, -1))

export function filterForm(snapshot: Snapshot, filters: Filters) {
  const sensors = [...new Set(snapshot.events.flatMap((e) => e.instruments))].sort()
  const states = [...new Set(snapshot.events.flatMap(statuses))].sort()
  const menu = <T extends string>(
    name: string,
    value: string,
    items: T[],
    label = (v: T): string => v,
  ) =>
    `<select id="${name}"><option value="">All</option>${items
      .map(
        (item) =>
          `<option value="${esc(item)}" ${item === value ? 'selected' : ''}>${esc(label(item))}</option>`,
      )
      .join('')}</select>`
  const time = (key: 'from' | 'until') =>
    `<input id="${key}" type="datetime-local" step="any" min="${timeValue(snapshot.start)}" max="${timeValue(snapshot.at)}" value="${timeValue(filters[key])}">`
  return `<form id="eventFilters" role="search" aria-label="Filter events" autocomplete="off">
    <h3>Filter events</h3>
    <label class="wide">Name or alias<input type="search" id="eventQuery" maxlength="128" placeholder="Event or object" value="${esc(filters.q)}"></label>
    <label title="Match any instrument on a case. Chart layers control which positions appear.">Instrument${menu('sensor', filters.sensor, sensors)}</label>
    <label>Status${menu('status', filters.status, states, (s) => labels[s])}</label>
    <label class="bound">Opened from · UTC${time('from')}</label>
    <label class="bound">Through · UTC${time('until')}</label>
    <button type="submit" id="applyFilters">Apply filters</button>
    <button type="button" id="clearFilters">Clear filters</button>
  </form>`
}

export function bindFilters(apply: (next: Filters) => void) {
  const form = get<HTMLFormElement>('eventFilters')
  const from = get<HTMLInputElement>('from'),
    until = get<HTMLInputElement>('until')
  form.oninput = () => until.setCustomValidity('')
  form.onsubmit = (e) => {
    e.preventDefault()
    if (from.valueAsNumber > until.valueAsNumber) {
      until.setCustomValidity('Choose an end at or after the start.')
      until.reportValidity()
      return
    }
    apply({
      q: get<HTMLInputElement>('eventQuery').value.trim(),
      sensor: get<HTMLSelectElement>('sensor').value,
      status: get<HTMLSelectElement>('status').value,
      from: from.value ? from.valueAsNumber : undefined,
      until: until.value ? until.valueAsNumber : undefined,
    })
  }
  get('clearFilters').onclick = () => apply(allEvents)
}
