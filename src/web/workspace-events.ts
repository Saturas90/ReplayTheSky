import type { Anchor, Received } from './workspace'
import { el, link, utc, fold, options } from './workspace-dom'
import { citation, states } from './workspace-decision'
import { filters } from './workspace-filter'
import { sky } from './workspace-sky'
import './workspace-events.css'

export type EventRow = {
  event: number
  decisions: number[]
  reports: number[]
  instruments: string[]
  measurements: Anchor[]
  positions: Anchor[]
  unmapped: string | null
}

type Change = {
  kind: 'new' | 'changed' | 'withdrawn'
  currentId: string | null
  previousIds: string[]
  members: string[]
  withdrawn: { event: string; object: string }[]
  replacements: number[]
}

export type EventResults = {
  eventIndex: {
    limited: boolean
    instruments: string[]
    rows: EventRow[]
    visible: number[]
    mapped: number
  }
  visit?: { previousRevision: string | null; changes: Change[] }
}

type Route = (id: string) => string

function review(snapshot: Received, href: Route, acknowledge: () => void) {
  const { visit, assessment, eventIndex } = snapshot
  if (!visit) return el('p', 'Visit comparison unavailable for this publication.', 'warning')
  const rows = new Map(eventIndex.rows.map((row) => [assessment.events[row.event].id, row]))
  const { changes, previousRevision } = visit
  const titles = { new: 'New', changed: 'Changed', withdrawn: 'Withdrawn' }
  const summary = Object.keys(titles)
    .map((kind) => changes.filter((c) => c.kind === kind).length + ' ' + kind)
    .join(' · ')
  const panel = fold('Since last visit · ' + (changes.length ? summary : 'No changes'))
  panel.className = 'event-review'
  panel.append(
    el(
      'small',
      (previousRevision ? 'Compared with ' + previousRevision.slice(0, 8) : 'No visit recorded yet') +
        ' · All report events, regardless of filters.',
    ),
  )
  for (const change of changes) {
    const item = el('article', '', 'visit-change')
    const name = change.members.join(' · ')
    const heading = el('h3')
    heading.append(el('span', titles[change.kind], 'state ' + change.kind))
    heading.append(change.currentId ? link(name, href(change.currentId)) : el('span', name))
    item.append(heading)
    for (const pair of change.withdrawn)
      item.append(el('p', 'Support withdrawn · ' + pair.event + ' · ' + pair.object))
    for (const id of change.previousIds) {
      if (!previousRevision) throw Error()
      item.append(
        link('Previous event · ' + id.slice(0, 8), '#revision=' + previousRevision + '&event=' + id),
      )
    }
    const row = change.currentId ? rows.get(change.currentId) : undefined
    const sources = new Set([...change.replacements, ...(row?.reports ?? [])])
    if (sources.size) {
      const evidence = el('div', '', 'visit-sources')
      const measurements = new Map(row?.measurements.map((m) => [m.report, m.claim]))
      const replacements = new Set(change.replacements)
      for (const i of sources) {
        const anchor = assessment.withdrawals[i] ? 'withdrawal' : measurements.get(i)
        const ref = citation(snapshot, i, anchor)
        const status = snapshot.reconciliation.versions[i]
        ref.prepend(el('small', (replacements.has(i) ? 'Replacement · ' : '') + status))
        evidence.append(ref)
      }
      item.append(fold('Sources (' + sources.size + ')', evidence))
    }
    panel.append(item)
  }
  if (previousRevision !== snapshot.revision) {
    const confirm = el('button', 'Acknowledge this revision')
    confirm.dataset.write = ''
    confirm.disabled = true
    confirm.onclick = acknowledge
    panel.append(confirm)
  } else panel.append(el('p', 'This revision has been acknowledged.'))
  return panel
}

function entry(snapshot: Received, row: EventRow, href: Route) {
  const event = snapshot.assessment.events[row.event]
  const n = row.decisions.length
  const a = link('', href(event.id), 'event-entry')
  const label = el('span', event.members.join(' · '))
  label.append(
    el(
      'small',
      event.closedAt
        ? 'Closed ' + utc(event.closedAt)
        : n
          ? n + (n === 1 ? ' assessment' : ' assessments')
          : 'No assessed candidates',
    ),
  )
  const status = new Set(row.decisions.map((i) => states[snapshot.assessment.decisions[i].state]))
  if (status.size) label.append(el('small', [...status].join(' · '), 'event-outcomes'))
  const query = snapshot.display.query.get('name')?.trim()
  if (query) {
    const matches = row.decisions
      .map((i) => snapshot.assessment.decisions[i])
      .filter((d) => d.object.includes(query))
    for (const match of matches) label.append(el('small', match.object + ' · ' + states[match.state]))
  }
  label.append(el('small', 'Opened ' + utc(event.openedAt)))
  if (row.instruments.length) label.append(el('small', row.instruments.join(' · ')))
  if (row.unmapped) label.append(el('small', 'Off map · ' + row.unmapped, 'off-map'))
  a.append(label, el('small', event.id.slice(0, 8), 'revision'))
  return a
}

export function mapLink(snapshot: Received, route: string) {
  const hidden = snapshot.display.hideMap
  return link(
    hidden ? 'Show map' : 'Hide map',
    hidden ? route.replace('&map=off', '') : route + '&map=off',
    'toggle-map',
  )
}

export function eventList(
  snapshot: Received,
  base: string,
  href: Route,
  acknowledge: () => void,
  signal: AbortSignal,
) {
  const root = el('div', '', 'event-browser')
  const { eventIndex: index, display, assessment } = snapshot
  if (index.limited) {
    root.append(
      el('p', 'Event search limit reached. Open a Circular below to inspect the reports.', 'warning'),
    )
    return root
  }
  if (display.latest) root.append(review(snapshot, href, acknowledge))
  root.append(filters(snapshot, base, signal))
  const header = el('div', '', 'event-count')
  const counts =
    index.visible.length +
    ' of ' +
    index.rows.length +
    ' events · ' +
    index.mapped +
    ' mapped · ' +
    (index.visible.length - index.mapped) +
    ' off map'
  header.append(el('h2', counts), mapLink(snapshot, base + options(display)))
  root.append(header)
  const results = el('div', '', 'event-results')
  const list = el('div', '', 'event-list')
  const active = el('div', '', 'event-index')
  const historical = el('div', '', 'event-index')
  for (const i of index.visible) {
    const row = index.rows[i]
    const group = assessment.events[row.event].closedAt ? historical : active
    group.append(entry(snapshot, row, href))
  }
  if (active.childElementCount) list.append(active)
  if (historical.childElementCount) {
    const older = fold('Historical events (' + historical.childElementCount + ')', historical)
    older.open = !active.childElementCount
    list.append(older)
  }
  if (!index.visible.length)
    list.append(
      el(
        'p',
        index.rows.length
          ? 'No events match these filters.'
          : 'No event could be identified from these reports.',
      ),
    )
  results.append(list)
  if (!display.hideMap && index.mapped) results.append(sky(snapshot, signal, href))
  root.append(results)
  return root
}

export function eventField(
  snapshot: Received,
  signal: AbortSignal,
  href: Route,
  eventId: string,
  point: number,
) {
  const { eventIndex: index, assessment } = snapshot
  const row = index.rows.find((row) => assessment.events[row.event].id === eventId)
  if (!row) return el('p', 'Position index unavailable for this event.')
  const panel = sky(snapshot, signal, href, row, point)
  if (row.positions.length) panel.querySelector('.sky-title')?.append(mapLink(snapshot, location.hash))
  if (!index.visible.includes(index.rows.indexOf(row)))
    panel.prepend(el('small', 'This event is outside the list filters.'))
  return panel
}
