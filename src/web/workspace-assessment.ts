import type { Received, Span } from './workspace'
import { citation, explanation, states, type Decision } from './workspace-decision'
import { el, fold, link, options, utc, selectEvent } from './workspace-dom'
import { eventField, eventList } from './workspace-events'
import { lookupKey, receiptLabel, route } from './workspace-fink'

type Episode = {
  id: string
  members: string[]
  openedAt: string
  openedBy: number[]
  predecessors: string[]
  closedAt: string | null
  closedBy: number[]
  successors: string[]
}
export type Assessment = {
  rule: string
  interpretation: string
  limited: boolean
  events: Episode[]
  links: Record<number, { events: string[]; joined: boolean; context: Span }>
  withdrawals: Record<number, { passage: Span }>
  withheldDiscussions: number[]
  decisions: Decision[]
  current: number[]
}

function caseBase(snapshot: Received, latest: boolean) {
  const pin = snapshot.lookup ? '&lookup=' + lookupKey(snapshot.lookup) : ''
  return '#revision=' + (latest ? 'latest' : snapshot.revision) + pin
}

export function reviewBase(snapshot: Received) {
  return '#revision=latest&review=' + snapshot.revision
}

export function caseRoute(snapshot: Received, event?: string, latest = false) {
  return (
    caseBase(snapshot, latest) +
    (latest ? '' : options(snapshot.display)) +
    (event ? '&event=' + event : '')
  )
}

export function pinInfo(snapshot: Received) {
  const { lookup, lookupReport } = snapshot
  const info = el('div', '', 'pin-info')
  if (!lookup || lookupReport === null) {
    info.append(
      el(
        'small',
        snapshot.display.query.has('at')
          ? 'Reports only · No Fink lookup is applied at this cutoff.'
          : 'Reports only · Open a saved Fink lookup to include detections.',
      ),
    )
    return info
  }
  const number = snapshot.cases.reports[lookupReport].number
  const source = route(
    { revision: lookup.revision, report: lookup.evaluation.scope.reportSha256, mode: lookup.mode },
    lookup.handle,
  )
  info.append(
    link('Saved lookup · GCN ' + number, source),
    el(
      'small',
      [
        lookup.mode === 'synthetic' ? 'Synthetic' : 'Fink',
        receiptLabel(lookup),
        lookup.handle.slice(0, 8),
      ].join(' · '),
    ),
    link(
      'Reports only',
      '#revision=' + snapshot.revision + (snapshot.display.hideMap ? '&map=off' : ''),
    ),
  )
  if (lookup.progress !== 'complete') info.append(el('small', 'Incomplete lookup', 'conflict'))
  return info
}

function eventLink(snapshot: Received, item: Episode, subtitle: string) {
  const entry = link('', caseRoute(snapshot, item.id), 'event-entry')
  const label = el('span', item.members.join(' · '))
  label.append(el('small', subtitle))
  entry.append(label, el('small', item.id.slice(0, 8), 'revision'))
  return entry
}

function disputed(snapshot: Received, root: HTMLElement) {
  const { assessment } = snapshot
  if (assessment.withheldDiscussions.length) {
    const disputed = el('section', '', 'open-discussions')
    disputed.append(
      el('h3', 'Competing discussions'),
      el('small', 'These direct links remain open. No group was inferred.'),
    )
    for (const i of assessment.withheldDiscussions) {
      const pair = assessment.links[i]
      const ref = citation(snapshot, i)
      ref.prepend(el('b', pair.events.join(' + ')))
      disputed.append(ref)
    }
    root.append(disputed)
  }
}

function lineage(snapshot: Received, event: Episode) {
  const panel = el('section', '', 'lineage')
  const { events, links, withheldDiscussions } = snapshot.assessment
  const byId = new Map(events.map((item) => [item.id, item]))
  function stage(title: string, date: string, reports: number[]) {
    const row = el('div', '', 'change')
    row.append(el('h3', title), el('small', utc(date)))
    for (const index of reports) row.append(citation(snapshot, index))
    panel.append(row)
  }
  function neighbours(title: string, ids: string[]) {
    if (!ids.length) return
    const list = el('div', '', 'related-events')
    list.append(el('h3', title))
    for (const id of ids) {
      const other = byId.get(id)
      if (!other) throw Error()
      list.append(eventLink(snapshot, other, other.closedAt ? 'Historical' : 'Active'))
    }
    panel.append(list)
  }
  panel.append(el('h2', 'Event history'))
  neighbours('Predecessors', event.predecessors)
  const restored = events
    .slice(0, events.indexOf(event))
    .some((item) => item.members.join('/') === event.members.join('/'))
  const opened =
    event.predecessors.length > 1 ? 'Merged' : event.members.length > 1 ? 'Paired' : 'Opened'
  stage(opened + (restored ? ' · Earlier grouping restored' : ''), event.openedAt, event.openedBy)
  if (event.closedAt) {
    stage(event.successors.length > 1 ? 'Split' : 'Closed', event.closedAt, event.closedBy)
    neighbours('Successors', event.successors)
  } else {
    // A competing discussion can leave the identity intact. Surface both
    // positions even if no new lineage edge was needed.
    const withheld = new Set(withheldDiscussions)
    const opening = new Set(event.openedBy)
    for (const [key, pair] of Object.entries(links)) {
      const i = Number(key)
      const version = snapshot.reconciliation.versions[i]
      if (version === 'earlier' || !pair.events.some((name) => event.members.includes(name))) continue
      if (opening.has(i) && version === 'current' && pair.joined && !withheld.has(i)) continue
      const title =
        version !== 'current'
          ? 'Unresolved edition'
          : withheld.has(i)
            ? 'Pairing held open'
            : pair.joined
              ? 'Reported pairing'
              : 'Reported separation'
      panel.append(el('small', title + ' · ' + pair.events.join(' + ')), citation(snapshot, i))
    }
  }
  if (!snapshot.display.query.has('at'))
    panel.append(link('Check this ID in latest reports', caseRoute(snapshot, event.id, true)))
  return panel
}

function decisions(snapshot: Received, event: Episode, base: string, selected?: string) {
  const { current, decisions } = snapshot.assessment
  const list = el('section', '', 'decisions')
  const suggestions = el('div')
  const other = el('div')
  const earlier = el('div')
  function entry(i: number, historical = false) {
    const item = decisions[i]
    const row = link('', base + '&decision=' + i, 'decision-entry')
    const name = el('strong', item.object)
    name.append(el('span', states[item.state], 'state ' + item.state))
    row.append(name, el('small', item.reason))
    if (historical || event.members.length > 1)
      row.append(el('small', [item.event, historical ? utc(item.at) : ''].filter(Boolean).join(' · ')))
    if (String(i) === selected) row.setAttribute('aria-current', 'page')
    return row
  }
  const now = new Set(current)
  for (const i of current) {
    const item = decisions[i]
    if (item.caseId !== event.id) continue
    const group = ['supported', 'proposed', 'disputed'].includes(item.state) ? suggestions : other
    group.append(entry(i))
  }
  for (let i = decisions.length - 1; i >= 0; i--)
    if (decisions[i].caseId === event.id && !now.has(i)) earlier.append(entry(i, true))
  if (!event.closedAt) {
    list.append(el('h2', 'Candidates'))
    if (suggestions.childElementCount)
      list.append(el('small', 'Candidates with the same status are tied.'), suggestions)
    else list.append(el('p', 'No active suggestions.'))
    if (other.childElementCount) list.append(el('h2', 'Other outcomes'), other)
  }
  if (earlier.childElementCount) {
    if (event.closedAt) list.append(el('h2', 'Decision history'), earlier)
    else {
      const log = fold('Earlier decisions (' + earlier.childElementCount + ')', earlier)
      log.open = Boolean(earlier.querySelector('[aria-current]'))
      list.append(log)
    }
  } else if (event.closedAt) list.append(el('p', 'No candidate decisions in this historical event.'))
  return list
}

export function savedCaseLink(root: HTMLElement) {
  const back = history.state
  if (root.dataset.route !== location.hash || back?.caseRoute !== location.hash) return
  if (back.sky) return
  const links = root.querySelectorAll('a')
  const item = links[back.link]
  return item?.hash === back.href ? item : [...links].find((item) => item.hash === back.href)
}

// Save the activating link only for this exact route. Nested disclosures
// reopen on Back, including a historical identity or superseded decision.
export function remember(root: HTMLElement, previous = '') {
  root.dataset.route = location.hash
  const priorDecision = previous.split('&observation=')[0]
  const source =
    savedCaseLink(root) ??
    (priorDecision.startsWith(location.hash + '&decision=')
      ? [...root.querySelectorAll('a')].find((item) => item.hash === priorDecision)
      : undefined)
  if (source) {
    source.id = 'return'
    for (let p = source.parentElement; p; p = p.parentElement)
      if (p instanceof HTMLDetailsElement) p.open = true
  }
  root.addEventListener('keydown', (event) => {
    if (event.key === ' ' && event.target instanceof HTMLAnchorElement) {
      event.preventDefault()
      if (!event.repeat) event.target.click()
    }
  })
  root.addEventListener('click', (event) => {
    const source = event.target instanceof Element && event.target.closest('a')
    if (!source) return
    history.replaceState(
      {
        ...history.state,
        caseRoute: location.hash,
        control: undefined,
        sky: undefined,
        instrument: root.querySelector<HTMLSelectElement>('.analysis select')?.selectedIndex,
        link: [...root.querySelectorAll('a')].indexOf(source),
        href: source.hash,
      },
      '',
    )
    const fromList = history.state?.fromList
    const nested = fromList && source.matches('.decision-entry, #close-decision, .sky-title .toggle-map')
    const opensEvent = source.matches('.event-entry, .visit-change a') && source.hash.includes('&event=')
    if (
      (opensEvent || nested) &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.shiftKey &&
      !event.altKey &&
      event.button === 0
    ) {
      event.preventDefault()
      selectEvent(source.hash, nested ? fromList + 1 : 1)
    }
  })
}

type Selection = {
  event?: Episode
  decision?: string
  previous: string
  observation: number
  positions?: HTMLElement
  point: number
  signal: AbortSignal
  acknowledge: () => void
}

export function casesAt(
  snapshot: Received,
  { event, decision, observation, previous, positions, point, signal, acknowledge }: Selection,
) {
  const root = el('div', '', 'case-view')
  if (event) {
    root.append(
      el(
        'small',
        (event.closedAt ? 'Historical event' : 'Active event') + ' · ' + event.id.slice(0, 8),
        'eyebrow',
      ),
      el('h1', event.members.join(' · ')),
    )
  }
  root.append(
    el(
      'p',
      snapshot.cases.mode !== 'strict-received'
        ? 'Report evidence only · Physical identity remains open.'
        : event
          ? 'Reconstructed from local receipts · Physical identity remains open.'
          : 'Local receipts · Physical identity remains open.',
    ),
    pinInfo(snapshot),
  )
  const href = (id: string) => caseRoute(snapshot, id)
  if (snapshot.assessment.limited) {
    root.append(
      el('p', 'Assessment limit reached. Event history and candidates are unavailable.', 'warning'),
    )
  } else if (!event) {
    const base = snapshot.display.latest ? reviewBase(snapshot) : caseBase(snapshot, false)
    root.append(eventList(snapshot, base, href, acknowledge, signal))
    disputed(snapshot, root)
  } else {
    const columns = el('div', '', 'case-columns')
    const base = caseRoute(snapshot, event.id) + (point ? '&point=' + point : '')
    const list = decisions(snapshot, event, base, decision)
    if (positions) list.append(positions)
    const changes = lineage(snapshot, event)
    if (decision !== undefined) {
      columns.append(list, explanation(snapshot, Number(decision), base, observation))
      root.append(columns, fold('Event history and related events', changes))
    } else {
      list.prepend(eventField(snapshot, signal, href, event.id, point))
      columns.append(list, changes)
      root.append(columns)
    }
  }
  remember(root, previous)
  return root
}
