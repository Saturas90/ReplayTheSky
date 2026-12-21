import './workspace.css'
import './workspace-assessment.css'
import {
  el,
  link,
  utc,
  fold,
  coordinates,
  decimal,
  request,
  reportId,
  routeTo,
  options,
} from './workspace-dom'
import { lookup, lookupKey, readLookup, type Saved, type Target } from './workspace-fink'
import { gcnPanel, type Gcn, type GcnCommand } from './workspace-gcn'
import { clock, readDisplay, reportMode, timeScope, type Display } from './workspace-filter'
import type { EventResults } from './workspace-events'
import {
  casesAt,
  caseRoute,
  pinInfo,
  remember,
  reviewBase,
  savedCaseLink,
  type Assessment,
} from './workspace-assessment'

export type Span = { field: string; role: string; start: number; end: number; text: string }
type Position = {
  raDeg: number
  decDeg: number
  frame: string | null
  radiusArcsec: number | null
  approximate: boolean
  confidencePercent: number | null
}
type Reading = {
  kind: string
  target: string | null
  detail:
    | null
    | { reason: string }
    | Position
    | {
        band: string
        mag: number
        sigmaMag: number | null
        date: string | null
        time: string | null
        scale: string | null
      }
    | {
        time: string
        scale: string | null
        date: { year: number | null; month: number; day: number } | null
      }
  passage: Span
  context: Span[]
}

type Circular = {
  number: string
  version: string | null
  subject: string | null
  receivedAt?: string
  availableBy?: string
  basis?: 'createdOn' | 'editedOn' | 'publicCapture'
  createdOn: string | null
  editedOn: string | null
  sha256?: string
  payloadSha256: string
  groupHint: string | null
  claims: Reading[]
  gaps: string[]
}

type Cases = {
  mode: 'strict-received' | 'strict-public' | 'reconstruction'
  cutoff: string
  extractor: string
  reports: Circular[]
}

export type Anchor = { report: number; claim: number }
type Work = {
  origin: Anchor
  at: string
  event: string | null
  instrument: string
  centreDegDecimal: [string, string]
  radiusArcsecDecimal: string | null
  deferred: string | null
}
type Discussion = { report: number; events: [string, string]; context: Span }
type Comparison = {
  first: Anchor
  second: Anchor
  discussion: number | null
  separationArcsec: number
  firstContainsSecond: boolean | null
  secondContainsFirst: boolean | null
  overlap: boolean | null
}
const edition = {
  current: 'Current',
  earlier: 'Earlier',
  conflict: 'Conflict',
  unordered: 'Unordered',
}
const change = {
  inside: 'Centre inside',
  outside: 'Centre outside',
  distanceOnly: 'Distance only',
  withdrawn: 'Support withdrawn',
  superseded: 'Comparison superseded',
}
export type Received = EventResults & {
  display: Display
  revision: string
  finkMode: Target['mode']
  timeVersion: string
  synthetic: boolean
  assessment: Assessment
  lookup: Saved['data'] | null
  lookupReport: number | null
  cases: Cases
  currentTriggerDiscrepancies: string[]
  reconciliation: {
    rule: string
    searchPolicy: string
    interpretation: string
    versions: (keyof typeof edition)[]
    discussions: Discussion[]
    historicalDiscussions: Discussion[]
    work: Work[]
    comparisons: Comparison[]
    history: { at: string; state: keyof typeof change; evidence: Comparison }[]
    comparisonLimitReached: boolean
  }
}
type Snapshot = Received | { revision: null; cases: null }

const view = document.querySelector<HTMLElement>('#view')!
const error = document.querySelector<HTMLElement>('#error')!
const status = document.querySelector<HTMLElement>('#status')!
const events = document.querySelector<HTMLAnchorElement>('#events')!
const gcn = document.querySelector<HTMLAnchorElement>('#gcn-link')!
const picker = document.querySelector<HTMLInputElement>('#file')!
const open = document.querySelector<HTMLButtonElement>('#import')!
const empty = document.querySelector<HTMLTemplateElement>('#empty')!
let generation = 0
let currentView: AbortController | undefined
let token = ''
let active = ''
let writing = false

function list(items: string[]) {
  const ul = el('ul')
  for (const item of items) ul.append(el('li', item))
  return ul
}

function source(span: Span) {
  return el('small', `${span.field} · UTF-8 bytes [${span.start}, ${span.end})`, 'anchor')
}

function bounds(detail: Position, work?: Work) {
  if (detail.radiusArcsec === null) return 'Radius unknown'
  const radius = work?.radiusArcsecDecimal ?? detail.radiusArcsec
  const confidence =
    detail.confidencePercent === null ? 'confidence unknown' : detail.confidencePercent + '% confidence'
  return `Radius ${detail.approximate || !work?.radiusArcsecDecimal ? '≈ ' : ''}${radius}″ · ${confidence}`
}

function interpretation({ detail, kind }: Reading, work?: Work) {
  if (!detail) return ''
  if ('reason' in detail) return detail.reason
  if ('raDeg' in detail) {
    return [
      detail.frame ?? 'Frame unknown',
      work ? coordinates(work.centreDegDecimal) : `RA ≈ ${detail.raDeg}° · Dec ≈ ${detail.decDeg}°`,
      bounds(detail, work),
    ].join(' · ')
  }
  if ('band' in detail) {
    const sigma = detail.sigmaMag === null ? '' : ' ± ' + detail.sigmaMag
    const time = detail.date
      ? `${detail.date} ${detail.time} ${detail.scale ?? '(scale unknown)'}`
      : 'Time unknown'
    const qualifier = kind === 'upper-limit' ? 'limit' : '='
    return `${detail.band} ${qualifier} ${detail.mag}${sigma} mag · ${time}`
  }
  const clock = `${detail.time} ${detail.scale ?? '(scale unknown)'}`
  if (!detail.date) return clock
  const { year, month, day } = detail.date
  if (year === null) {
    const name = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ')[month - 1]
    return `${name} ${day} (year unknown) ${clock}`
  }
  const date = [year, month, day].map((n, i) => String(n).padStart(i === 0 ? 4 : 2, '0')).join('-')
  return `${date} ${clock}`
}

const labels = new Map([
  ['position', 'Position'],
  ['trigger-id', 'Trigger ID'],
  ['trigger', 'Trigger time'],
  ['event', 'Event name'],
  ['instrument', 'Instrument'],
  ['reference', 'GCN citation'],
  ['proposed', 'Candidate proposed'],
  ['denied', 'Candidate denied'],
  ['measurement', 'Measurement'],
  ['upper-limit', 'Upper limit'],
  ['caution', 'Caution'],
  ['unresolved', 'Unresolved'],
])

function reading(
  claim: Reading,
  work: Work | undefined,
  analysis: Received['reconciliation'],
  hasLookup: boolean,
) {
  const section = el('section', '', 'claim')
  const heading = el('h3', labels.get(claim.kind) ?? claim.kind)
  if (claim.target) heading.append(el('span', claim.target))
  section.append(heading)
  const detail = interpretation(claim, work)
  if (detail) section.append(el('p', detail))
  if (work) {
    const active = analysis.versions[work.origin.report] === 'current'
    const state = work.deferred
      ? 'Deferred · ' + work.deferred
      : hasLookup
        ? 'See the saved Fink lookup'
        : (active ? 'Pending' : 'Previously pending') + ' · No request sent'
    section.append(
      el('small', (active ? 'Cone search' : 'Past cone search (inactive)') + ' · ' + state, 'search'),
      el(
        'small',
        ['Derived retrospectively', work.event, analysis.searchPolicy, utc(work.at)]
          .filter(Boolean)
          .join(' · '),
      ),
    )
  }
  section.append(el('blockquote', claim.passage.text), source(claim.passage))
  if (claim.context.length) {
    const context = el('dl', '', 'context')
    for (const span of claim.context) {
      const field = el('dd', span.text)
      field.append(source(span))
      context.append(el('dt', span.role), field)
    }
    section.append(fold('Passage context', context))
  }
  return section
}

function availability(report: Circular, mode: Cases['mode']) {
  if (report.receivedAt) return 'Received ' + utc(report.receivedAt)
  if (!report.basis || !report.availableBy) throw Error()
  const basis =
    mode === 'reconstruction'
      ? { createdOn: 'Inferred from creation', editedOn: 'Inferred from edit', publicCapture: '' }
      : { createdOn: 'Original release', editedOn: 'Edit', publicCapture: 'Public capture' }
  return basis[report.basis] + ' · ' + utc(report.availableBy)
}

function provenance(report: Circular, cases: Cases, historical: boolean) {
  const aside = el('aside')
  const info = el('dl')
  for (const [label, value] of [
    ['Availability', availability(report, cases.mode)],
    ['Original creation', utc(report.createdOn)],
    ['Edited', utc(report.editedOn)],
    ['Version', report.version ?? 'Unknown'],
    ['Extractor', cases.extractor],
  ])
    info.append(el('dt', label), el('dd', value))
  const ids = el('dl')
  if (report.sha256) {
    info.append(
      el('dt', 'Archive group hint'),
      el('dd', report.groupHint?.trim() ? report.groupHint : 'Unknown'),
    )
    ids.append(el('dt', 'File SHA-256'), el('dd', report.sha256))
  }
  ids.append(el('dt', 'Publication SHA-256'), el('dd', report.payloadSha256))
  aside.append(el('h2', 'Source record'), info)
  if (!historical && decimal.test(report.number)) {
    const archive = link(
      'GCN Circular ' + report.number,
      'https://gcn.nasa.gov/circulars/' + report.number,
      'archive',
    )
    archive.target = '_blank'
    archive.rel = 'noopener noreferrer'
    aside.append(archive, el('small', 'External archive · May include later edits'))
  }
  aside.append(fold(report.sha256 ? 'File and publication digests' : 'Publication digest', ids))
  if (report.gaps.length)
    aside.append(fold('Extraction gaps (' + report.gaps.length + ')', list(report.gaps)))
  return aside
}

function version(report: Circular) {
  return report.version === null ? 'Version unknown' : 'Version ' + report.version
}

function versionLinks(snapshot: Received, selected: number) {
  const { reports } = snapshot.cases
  const { versions } = snapshot.reconciliation
  const variants = reports.map((_, i) => i).filter((i) => reports[i].number === reports[selected].number)
  if (variants.length < 2) return
  const menu = el('div', '', 'versions')
  menu.setAttribute('role', 'navigation')
  menu.setAttribute('aria-label', 'Report versions')
  for (const i of variants) {
    const report = reports[i]
    const status = versions[i]
    const token =
      status === 'conflict' || status === 'unordered' || !report.version
        ? ' · ' + reportId(report).slice(0, 8)
        : ''
    const item = link(version(report) + ' · ' + edition[status] + token, routeTo(snapshot, i))
    if (i === selected) item.setAttribute('aria-current', 'page')
    menu.append(item)
  }
  view.append(menu)
  if (!variants.some((i) => versions[i] === 'current'))
    view.append(el('p', 'No single version is current for this Circular.', 'warning'))
  if (versions[selected] === 'conflict')
    view.append(
      el('p', 'Publication content or metadata differ for the same version or edit time.', 'warning'),
    )
  if (versions[selected] === 'unordered')
    view.append(el('p', 'The available version evidence cannot order these variants.', 'warning'))
}

function evidence(snapshot: Received, index: number, anchor?: string, saved?: Saved) {
  const { cases, reconciliation: analysis } = snapshot
  const report = cases.reports[index]
  const status = analysis.versions[index]
  view.append(
    el('p', 'GCN Circular ' + report.number + ' · ' + edition[status], 'eyebrow'),
    el('h1', report.subject?.trim() ? report.subject : 'Untitled report'),
  )
  versionLinks(snapshot, index)
  const pairing = snapshot.assessment.links[index]
  const discussion =
    pairing ??
    [...analysis.discussions, ...analysis.historicalDiscussions].find((d) => d.report === index)
  if (discussion) {
    const context = el('section', '', 'discussion')
    const contested =
      status === 'conflict' ||
      status === 'unordered' ||
      snapshot.assessment.withheldDiscussions.includes(index)
    context.append(
      el(
        'h2',
        pairing?.joined === false
          ? 'Separate discussions'
          : contested
            ? 'Contested discussion'
            : status === 'current'
              ? 'Shared discussion'
              : 'Earlier discussion',
      ),
      el('p', discussion.events.join(' · ') + ' · No physical confirmation.'),
      el('blockquote', discussion.context.text),
      source(discussion.context),
    )
    if (anchor === 'discussion') context.id = 'passage'
    view.append(context)
  }
  const withdrawal = snapshot.assessment.withdrawals[index]
  if (withdrawal) {
    const item = el('section', '', 'discussion')
    item.append(
      el('h2', 'Reported withdrawal'),
      el('blockquote', withdrawal.passage.text),
      source(withdrawal.passage),
    )
    if (anchor === 'withdrawal') item.id = 'passage'
    view.append(item)
  }
  const columns = el('div', '', 'columns')
  const claims = el('article')
  claims.append(
    el('h2', 'Reported claims'),
    el(
      'p',
      'These passages describe the report. A mention alone cannot establish a physical association.',
    ),
  )
  const names: HTMLElement[] = []
  const work = new Map(
    analysis.work.filter((w) => w.origin.report === index).map((w) => [w.origin.claim, w]),
  )
  const cones = [...work.values()].filter((item) => !item.deferred)
  const named = new Set(
    report.claims
      .filter((c) => ['proposed', 'measurement', 'upper-limit'].includes(c.kind))
      .map((c) => c.target),
  )
  if (snapshot.lookup) {
    const pin = pinInfo(snapshot)
    remember(pin)
    view.append(pin)
  } else if (
    report.sha256 &&
    !snapshot.display.query.has('at') &&
    status === 'current' &&
    (cones.length || named.size)
  ) {
    const target = { revision: snapshot.revision, report: report.sha256, mode: snapshot.finkMode }
    view.append(
      lookup(
        target,
        report.number,
        cones.length,
        named.size,
        saved,
        (retry) => void refresh(target, retry),
      ),
    )
  } else if (saved) throw Error()
  for (const [i, claim] of report.claims.entries()) {
    const item = reading(claim, work.get(i), analysis, Boolean(saved) || snapshot.lookupReport === index)
    if (anchor === String(i)) item.id = 'passage'
    if (['event', 'instrument', 'reference'].includes(claim.kind)) names.push(item)
    else claims.append(item)
  }
  if (names.length) {
    const details = fold('Names, instruments and citations (' + names.length + ')', ...names)
    details.open = names.length === report.claims.length || names.some((item) => item.id === 'passage')
    claims.append(details)
  }
  if (!report.claims.length) {
    claims.append(el('p', 'No supported claims were extracted.', 'warning'))
    if (report.gaps.length) claims.append(list(report.gaps))
  }
  columns.append(claims, provenance(report, cases, snapshot.display.query.has('at')))
  view.append(columns)
}

function comparison(snapshot: Received, pair: Comparison) {
  const { reports } = snapshot.cases
  const { work } = snapshot.reconciliation
  function reportLink(index: number, source: string | number, prefix = '') {
    const { number, version } = reports[index]
    return link(
      prefix + 'GCN ' + number + (version ? ' · v' + version : ''),
      routeTo(snapshot, index, source),
    )
  }
  function point(anchor: Anchor) {
    const item = work.find((w) => w.origin.report === anchor.report && w.origin.claim === anchor.claim)
    if (!item) throw Error()
    return item
  }
  function position(item: Work, other: Work, contains: boolean | null) {
    const { report, claim } = item.origin
    const detail = reports[report].claims[claim].detail
    if (!detail || !('raDeg' in detail)) throw Error()
    const panel = el('div', '', 'position')
    const title = el('h3', item.instrument)
    if (item.event) title.append(el('span', item.event))
    const containment =
      contains === null
        ? 'Centre containment unknown'
        : other.instrument + ' centre ' + (contains ? 'inside' : 'outside') + ' this radius'
    panel.append(
      title,
      el('p', coordinates(item.centreDegDecimal)),
      el('p', bounds(detail, item)),
      el('small', containment),
      reportLink(report, claim),
    )
    return panel
  }
  const first = point(pair.first)
  const second = point(pair.second)
  const section = el('div', '', 'comparison')
  const result = el('div', '', 'result')
  const d = pair.separationArcsec
  result.append(
    el('strong', '≈ ' + (d > 0 && d < 0.0001 ? d.toPrecision(4) : d.toFixed(4)) + '″'),
    el('span', 'Angular separation · J2000'),
    el(
      'small',
      pair.overlap === null
        ? 'Footprint overlap unknown'
        : pair.overlap
          ? 'Footprints overlap'
          : 'Footprints do not overlap',
    ),
  )
  section.append(
    result,
    position(first, second, pair.firstContainsSecond),
    position(second, first, pair.secondContainsFirst),
  )
  if (pair.discussion !== null)
    result.append(reportLink(pair.discussion, 'discussion', 'Shared discussion · '))
  return section
}

// Keep just the selected pair in the DOM. A single position or discussion
// can participate in thousands of comparisons and historical changes.
function inspect<T>(
  label: string,
  items: T[],
  describe: (item: T) => string,
  render: (item: T) => HTMLElement,
  initial = 0,
) {
  const panel = el('div', '', 'inspector')
  const selected = el('div')
  const index = items[initial] ? initial : 0
  if (items.length > 1) {
    const menu = el('select')
    menu.setAttribute('aria-label', label)
    for (const [i, item] of items.entries()) menu.append(el('option', i + 1 + ' · ' + describe(item)))
    menu.selectedIndex = index
    menu.addEventListener('change', () => selected.replaceChildren(render(items[menu.selectedIndex])))
    panel.append(menu)
  }
  selected.append(render(items[index]))
  panel.append(selected)
  return panel
}

function comparisons(snapshot: Received) {
  const { comparisons, history, interpretation, rule, comparisonLimitReached } = snapshot.reconciliation
  if (comparisonLimitReached)
    view.append(
      el(
        'p',
        'Comparison limit reached. Positions remain available in the reports. Comparisons and their history are unavailable.',
        'warning',
      ),
    )
  if (!comparisons.length && !history.length) return
  const back = window.history.state?.revision === snapshot.revision ? window.history.state : null
  const section = el('section', '', 'analysis')
  section.append(el('h2', 'Instrument positions'), el('small', interpretation))
  if (comparisons.length) {
    function describe({ report, claim }: Anchor) {
      const source = snapshot.cases.reports[report]
      const { target, passage } = source.claims[claim]
      return `${target} · GCN ${source.number} · ${passage.field} byte ${passage.start}`
    }
    section.append(
      inspect(
        'Current comparison',
        comparisons,
        (pair) => describe(pair.first) + ' / ' + describe(pair.second),
        (pair) => comparison(snapshot, pair),
        back?.pair,
      ),
    )
  } else section.append(el('p', 'No current comparison.'))
  const pair = section.querySelector('select')
  if (history.length) {
    const withdrawn = history.filter((record) => record.state === 'withdrawn').length
    const title =
      'Comparison history (' + history.length + ')' + (withdrawn ? ' · ' + withdrawn + ' withdrawn' : '')
    const log = fold(title)
    function showHistory() {
      log.append(
        el('small', 'Reconstructed on the selected clock · ' + rule),
        inspect(
          'Comparison change',
          history.slice().reverse(),
          (record) => change[record.state] + ' · ' + utc(record.at),
          (record) => {
            const item = el('div')
            item.append(
              el('h3', change[record.state]),
              el('p', 'Effective ' + utc(record.at)),
              comparison(snapshot, record.evidence),
            )
            return item
          },
          back?.record,
        ),
      )
    }
    if (back?.expanded) {
      showHistory()
      log.open = true
    } else log.addEventListener('toggle', showHistory, { once: true })
    section.append(log)
  }
  // Save just the controls and activating link in this revision's history entry.
  section.addEventListener('click', (event) => {
    if (!(event.target instanceof HTMLAnchorElement)) return
    const log = section.querySelector('details')
    window.history.replaceState(
      {
        revision: snapshot.revision,
        pair: pair?.selectedIndex,
        expanded: log?.open,
        record: log?.querySelector('select')?.selectedIndex,
        link: [...section.querySelectorAll('a')].indexOf(event.target),
      },
      '',
    )
  })
  const source = section.querySelectorAll('a')[back?.link]
  if (source) source.id = 'return'
  view.append(section)
}

// Rust supplies ordered changes keyed by two report/claim anchors. Keep
// earlier pairs until their withdrawal or replacement, including changes
// in the opening batch. Removing the trailing Z preserves the exact order
// of UTC instants with and without fractional seconds, beyond JS Date.
function positionsAt(history: Received['reconciliation']['history'], at: string) {
  const active = new Map<string, Comparison>()
  const cutoff = at.slice(0, -1)
  for (const change of history) {
    if (change.at.slice(0, -1) > cutoff) break
    const { first, second } = change.evidence
    const key = [first.report, first.claim, second.report, second.claim].join('/')
    if (change.state === 'withdrawn' || change.state === 'superseded') active.delete(key)
    else active.set(key, change.evidence)
  }
  return [...active.values()]
}

// Show only comparisons supplied by Rust for these exact member names.
function relatedPositions(snapshot: Received, event: Assessment['events'][number]) {
  const { work, comparisons, history, comparisonLimitReached } = snapshot.reconciliation
  if (comparisonLimitReached)
    return el('p', 'Position comparisons unavailable. The comparison limit was reached.', 'warning')
  const names = new Map(
    work.map((item) => [[item.origin.report, item.origin.claim].join('/'), item.event]),
  )
  const scoped = (anchor: Anchor) =>
    event.members.includes(names.get([anchor.report, anchor.claim].join('/')) ?? '')
  const pairs = (event.closedAt ? positionsAt(history, event.openedAt) : comparisons).filter(
    (pair) => scoped(pair.first) && scoped(pair.second),
  )
  if (!pairs.length) return
  const panel = el('div', '', 'analysis related-positions')
  panel.append(
    el('h2', event.closedAt ? 'Positions at opening' : 'Current positions'),
    inspect(
      'Event positions',
      pairs,
      (pair) =>
        'GCN ' +
        snapshot.cases.reports[pair.first.report].number +
        ' / GCN ' +
        snapshot.cases.reports[pair.second.report].number,
      (pair) => comparison(snapshot, pair),
      window.history.state?.caseRoute === location.hash ? window.history.state.instrument : 0,
    ),
  )
  return panel
}

type CaseLink = {
  revision?: string
  eventId?: string
  decision?: string
  observation?: string
  point?: string
}

// Keep nanoseconds and leap seconds. Trimming the zone suffix and trailing
// fractional zeros gives canonical UTC strings in chronological order.
function exact(stamp: string) {
  if (!/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d{1,9})?Z$/.test(stamp)) throw Error()
  return stamp.replace(/(\.\d*?)0+Z$/, '$1Z').replace(/\.?Z$/, '')
}

function checkReports(cases: Cases, at: string | null) {
  const cutoff = exact(cases.cutoff)
  if (at && exact(at) !== cutoff) throw Error()
  for (const r of cases.reports) {
    if (!decimal.test(r.number) || !/^[a-f0-9]{64}$/.test(r.payloadSha256)) throw Error()
    if (cases.mode === 'strict-received') {
      if (!r.receivedAt || exact(r.receivedAt) > cutoff || !r.sha256 || !/^[a-f0-9]{64}$/.test(r.sha256))
        throw Error()
      continue
    }
    if (!r.availableBy || exact(r.availableBy) > cutoff || r.sha256 || r.receivedAt || r.groupHint)
      throw Error()
    if (r.createdOn && exact(r.createdOn) > exact(r.availableBy)) throw Error()
    if (
      r.basis === 'publicCapture' &&
      cases.mode === 'strict-public' &&
      !r.editedOn &&
      (!r.createdOn || r.version !== '1')
    )
      continue
    if (r.basis === 'editedOn' && r.availableBy === r.editedOn) continue
    if (r.basis === 'createdOn' && r.version === '1' && !r.editedOn && r.availableBy === r.createdOn)
      continue
    throw Error()
  }
}

function render(
  snapshot: Snapshot,
  selected: string,
  previous: string,
  anchor?: string,
  saved?: Saved,
  { eventId, decision, observation, point }: CaseLink = {},
) {
  const { revision, cases } = snapshot
  if (!cases) {
    view.append(empty.content.cloneNode(true))
    document.querySelector('#choose')!.addEventListener('click', () => open.click())
    return
  }
  const route = caseRoute(snapshot)
  const { reconciliation: analysis, currentTriggerDiscrepancies } = snapshot
  const index = cases.reports.findIndex((r) => reportId(r) === selected)
  const report = cases.reports[index]
  events.href = route
  active = report ? reportId(report) : ''
  if (selected && !report) {
    history.replaceState(null, '', route)
    error.textContent = 'Report unavailable in this revision.'
  }
  const event =
    !snapshot.assessment.limited && eventId
      ? snapshot.assessment.events.find((item) => item.id === eventId)
      : undefined
  if (eventId && !event) {
    history.replaceState(null, '', route)
    error.textContent = 'Event unavailable in this view.'
  }
  if (event && point) {
    const row = snapshot.eventIndex.rows.find((row) => snapshot.assessment.events[row.event] === event)
    if (!row?.positions[Number(point)]) {
      history.replaceState(history.state, '', location.hash.replace('&point=' + point, ''))
      error.textContent = 'Position unavailable for this event.'
      point = undefined
    }
  }
  const choice = snapshot.assessment.decisions[Number(decision)]
  if (
    decision &&
    event &&
    (choice?.caseId !== event.id ||
      (observation && Number(observation) >= choice.observations.length + choice.uncompared.length))
  ) {
    history.replaceState(null, '', route + '&event=' + event.id + (point ? '&point=' + point : ''))
    error.textContent = 'Decision unavailable for this event.'
    decision = undefined
    observation = undefined
  }
  const bar = el('div', '', 'bar')
  if (report || event) {
    const back = link('← Events', route)
    if (event) back.id = 'close-event'
    bar.append(back)
  }
  bar.append(
    el('span', (snapshot.display.latest ? 'Latest ' : 'Pinned ') + revision.slice(0, 8), 'revision'),
    clock(snapshot, event?.id, saved?.data.receivedAt),
    snapshot.display.latest ? link('Pin view', route) : link('Latest events', '/'),
  )
  view.append(bar)
  if (snapshot.synthetic)
    view.append(el('small', 'Synthetic test workspace · Isolated from live evidence'))
  if (cases.mode !== 'strict-received') {
    const text =
      cases.mode === 'strict-public'
        ? 'Verified GCN releases and public captures only. Local files and undated releases without a capture are excluded.'
        : 'Archive reconstruction · Dates inferred from report metadata. Present-day selection bias and gaps apply to all conclusions. Undated editions are excluded. No lead scoring.'
    const limits = el('p', text + ' ', 'warning')
    limits.append(link('Inspect local receipts', '#revision=' + revision))
    view.append(limits)
  }
  if (currentTriggerDiscrepancies.length) {
    view.append(
      el('p', 'Conflicting trigger times in this revision', 'warning'),
      list(currentTriggerDiscrepancies),
    )
  }
  if (report) {
    evidence(snapshot, index, anchor, saved)
    if (anchor && !view.querySelector('#passage')) {
      history.replaceState(null, '', routeTo(snapshot, index))
      error.textContent = 'Passage unavailable in this report.'
    }
    return
  }
  if (!event) view.append(el('h1', 'Events'))
  if (event && decision) active = location.hash
  const current = generation
  view.append(
    casesAt(snapshot, {
      event,
      decision,
      previous,
      observation: Number(observation ?? 0),
      point: Number(point ?? 0),
      signal: currentView!.signal,
      acknowledge: () => void acknowledge(snapshot, current),
      positions: event && !decision ? relatedPositions(snapshot, event) : undefined,
    }),
  )
  if (event) return
  comparisons(snapshot)
  const discussions = new Map([
    ...analysis.discussions.map((d) => [d.report, 'Shared discussion'] as const),
    ...analysis.historicalDiscussions.map((d) => [d.report, 'Earlier discussion'] as const),
  ])
  const rows = el('ul', '', 'rows')
  if (history.state) rows.addEventListener('click', () => history.replaceState(null, ''))
  for (const [i, item] of cases.reports.entries()) {
    const row = link('', routeTo(snapshot, i))
    const state = analysis.versions[i]
    const label = el('small', version(item))
    label.append(el('small', edition[state], state))
    const title = el('span', item.subject?.trim() ? item.subject : 'Untitled report')
    if (discussions.has(i)) title.append(el('small', discussions.get(i)))
    const receipt = el('small', availability(item, cases.mode))
    if (item.groupHint?.trim()) receipt.append(el('small', 'Archive group hint · ' + item.groupHint))
    row.append(el('b', 'GCN ' + item.number), title, label, receipt)
    const li = el('li')
    li.append(row)
    rows.append(li)
    if (reportId(item) === previous && !view.querySelector('#return')) row.id = 'return'
  }
  view.append(el('h2', 'Circulars'), rows)
}

function enableImport() {
  open.disabled = !token || writing
  for (const button of view.querySelectorAll<HTMLButtonElement>('button[data-write]'))
    button.disabled = open.disabled
  const choose = document.querySelector<HTMLButtonElement>('#choose')
  if (choose) choose.disabled = open.disabled
}

function showGcn(data: Gcn, signal: AbortSignal, returnTo?: string) {
  const panel = gcnPanel(data, signal, (command) => void requestGcn(command))
  view.replaceChildren(panel)
  const saved = panel.querySelector<HTMLAnchorElement>('.gcn-top a')
  if (saved && saved.hash === returnTo) {
    saved.focus({ preventScroll: true })
    saved.scrollIntoView({ block: 'nearest' })
    return
  }
  const heading = panel.querySelector('h1')!
  heading.tabIndex = -1
  heading.focus({ preventScroll: true })
  window.scrollTo(0, 0)
}

async function requestGcn(command: GcnCommand) {
  if (writing || !token || location.hash !== '#gcn') return
  const current = generation
  let notice = ''
  writing = true
  enableImport()
  error.textContent = ''
  status.textContent = 'Requesting Circulars… You can reopen GCN to check saved progress.'
  window.scrollTo(0, 0)
  try {
    const response = await fetch('/api/gcn', {
      ...request,
      method: 'POST',
      headers: { 'X-Import-Token': token, 'Content-Type': 'application/json' },
      body: JSON.stringify({ ...command, retain: true }),
    })
    if (current !== generation) return
    if (response.status === 403) {
      error.textContent = 'Session expired. Reload the workspace to continue.'
      return
    }
    if (response.status === 409) {
      error.textContent =
        'Another import may be active or the saved action changed. Reload to check progress.'
      return
    }
    if (response.status === 422) {
      const { error: code, trackingLimit } = await response.json()
      if (current !== generation) return
      if (code !== 'EvaluationTooLarge') throw Error()
      error.textContent = 'This action exceeds local GCN capacity. Check saved progress before retrying.'
      if (
        typeof command.operation === 'object' &&
        'import' in command.operation &&
        Number.isSafeInteger(trackingLimit) &&
        trackingLimit > 0
      )
        error.textContent +=
          ' The workspace can track up to ' +
          trackingLimit +
          ' Circular numbers. Try fewer new numbers or select one you already track.'
      return
    }
    if (!response.ok) throw Error()
    const data: Gcn = await response.json()
    if (current !== generation) return
    if (!data.snapshot || data.mode !== command.mode) throw Error()
    if (
      typeof command.operation === 'object' &&
      'resume' in command.operation &&
      command.operation.resume === data.snapshot.run.id &&
      data.snapshot.run.progress === 'complete'
    )
      notice = 'No pending requests found. Showing the last saved action.'
    currentView?.abort()
    currentView = new AbortController()
    showGcn(data, currentView.signal)
  } catch {
    if (current === generation)
      error.textContent =
        'Import could not be confirmed. Reload to check saved progress before retrying.'
  } finally {
    if (current === generation) status.textContent = notice
    writing = false
    // Back may have loaded a checkpoint before this action finished. Only
    // the operational tab can read fresh progress, never a pinned event.
    if (current !== generation && location.hash === '#gcn') await load()
    else enableImport()
  }
}

async function acknowledge(snapshot: Received, current: number) {
  if (!token || writing || !snapshot.display.latest || !snapshot.visit || current !== generation) return
  const fragment = location.hash
  const revision = snapshot.revision
  const here = () => current === generation && location.hash === fragment
  writing = true
  enableImport()
  error.textContent = ''
  status.textContent = 'Recording this visit…'
  try {
    const result = await fetch('/api/events/acknowledge', {
      ...request,
      method: 'POST',
      headers: { 'X-Import-Token': token, 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision }),
      signal: AbortSignal.timeout(30000),
    })
    if (!here()) return
    if (result.status === 409) {
      error.textContent = 'The publication changed or another write is active.'
      error.append(link('Open latest events', '/'))
      window.scrollTo(0, 0)
      return
    }
    if (!result.ok || (await result.json()).revision !== revision) throw Error()
    if (here()) await load('Visit recorded for revision ' + revision.slice(0, 8) + '.')
  } catch {
    if (here()) {
      error.textContent = 'Visit could not be confirmed. Reload to check the latest events.'
      window.scrollTo(0, 0)
    }
  } finally {
    if (here()) status.textContent = ''
    writing = false
    enableImport()
  }
}

async function load(message = '', warning = '') {
  const current = ++generation
  currentView?.abort()
  const controller = new AbortController()
  currentView = controller
  const previous = active
  active = token = ''
  enableImport()
  events.href = '/'
  view.replaceChildren()
  error.textContent = ''
  status.textContent = 'Opening events…'
  const fragment = location.hash
  const importing = fragment === '#gcn'
  const selectedTab = importing ? gcn : events
  const otherTab = importing ? events : gcn
  otherTab.removeAttribute('aria-current')
  selectedTab.setAttribute('aria-current', 'page')
  if (importing) {
    status.textContent = 'Opening saved GCN progress…'
    try {
      const response = await fetch('/api/gcn/progress', { ...request, signal: controller.signal })
      if (!response.ok) throw Error()
      const data: Gcn = await response.json()
      if (current !== generation) return
      showGcn(data, controller.signal, history.state?.gcnReturn)
      token = response.headers.get('x-import-token') ?? ''
      enableImport()
    } catch {
      if (current !== generation) return
      error.textContent = 'Saved GCN progress unavailable. Check the workspace and local evidence.'
      view.replaceChildren(link('Open latest events', '/'))
    }
    status.textContent = ''
    return
  }
  let unavailable = Boolean(fragment)
  const { route, query, pin, hideMap } = readDisplay(fragment)
  const review = /^#revision=latest&review=([0-9a-f]{32})$/.exec(route)?.[1]
  const parsed =
    /^#revision=([0-9a-f]{32})&report=([0-9a-f]{64})(?:&source=(discussion|withdrawal|[0-9]{1,3})|&fink=(latest|[0-9a-f]{32})(?:&(d|row)=(\d{1,5})&candid=(\d{1,128}))?)?$/.exec(
      route,
    )
  const selection =
    /^#revision=(?<revision>[0-9a-f]{32}|latest)(?:&event=(?<eventId>[0-9a-f]{64})(?:&point=(?<point>[1-9]\d{0,4}))?(?:&decision=(?<decision>0|[1-9]\d{0,3})(?:&observation=(?<observation>0|[1-9]\d{0,4}))?)?)?$/.exec(
      route,
    )?.groups
  const revision = review ? 'latest' : (parsed?.[1] ?? selection?.revision)
  try {
    const at = query.get('at')
    const latest = !revision || revision === 'latest'
    if (
      (fragment && !revision) ||
      (latest && (selection?.decision || selection?.point)) ||
      (pin && (review || parsed?.[4])) ||
      !reportMode(query) ||
      (query.has('clock') && !at) ||
      (at && (latest || parsed?.[4] || pin))
    ) {
      history.replaceState(null, '', '/')
      throw Error()
    }
    const path = pin
      ? '/' + revision + '/lookup/' + pin
      : revision && revision !== 'latest'
        ? '/' + revision
        : ''
    const parameters = new URLSearchParams(query)
    if (review) parameters.set('review', review)
    const result = await fetch(
      '/api/events' + path + (parameters.size ? '?' + parameters.toString() : ''),
      {
        ...request,
        signal: controller.signal,
      },
    )
    if (current !== generation || location.hash !== fragment) return
    if (result.status === 404) {
      unavailable = true
      token = result.headers.get('x-import-token') ?? ''
      enableImport()
    }
    if (!result.ok) throw Error()
    const snapshot: Snapshot = await result.json()
    if (current !== generation || location.hash !== fragment) return
    if (revision && revision !== 'latest' && snapshot.revision !== revision) throw Error()
    if (review && snapshot.revision !== review) throw Error()
    if (snapshot.revision !== null && !/^[0-9a-f]{32}$/.test(snapshot.revision)) throw Error()
    if (snapshot.cases) {
      if (
        snapshot.lookup
          ? lookupKey(snapshot.lookup) !== pin || snapshot.lookup.mode !== snapshot.finkMode
          : pin
      )
        throw Error()
      if ((!latest || pin) && snapshot.visit) throw Error()
      if (snapshot.cases.mode !== reportMode(query)) throw Error()
      checkReports(snapshot.cases, at)
      const reviewing = latest && !pin && !selection?.eventId && (!review || !!snapshot.visit)
      snapshot.display = { query, pin, hideMap, latest: reviewing }
      if (latest) {
        const canonical = reviewing
          ? reviewBase(snapshot) + options(snapshot.display)
          : caseRoute(snapshot, selection?.eventId)
        if (canonical !== fragment) {
          const back = history.state
          history.replaceState(
            back?.caseRoute === fragment ? { ...back, caseRoute: canonical } : back,
            '',
            canonical,
          )
        }
      }
      // Resolve identity before displaying a single search field. Re-read
      // the same prefix without the rejected link's names and filters.
      const missingEvent =
        selection?.eventId && !snapshot.assessment.events.some((e) => e.id === selection.eventId)
      const missingReport = parsed && !snapshot.cases.reports.some((r) => reportId(r) === parsed[2])
      const scope = timeScope(query)
      if ((missingEvent || missingReport) && (query.size > scope.size || parsed?.[4])) {
        snapshot.display.query = scope
        history.replaceState(null, '', caseRoute(snapshot))
        return load(
          '',
          missingEvent ? 'Event unavailable in this view.' : 'Report unavailable in this revision.',
        )
      }
    } else if (fragment) {
      history.replaceState(null, '', '/')
      throw Error()
    }
    let saved: Saved | undefined
    if (parsed?.[4] && snapshot.cases) {
      try {
        saved = await readLookup(
          { revision: snapshot.revision, report: parsed[2], mode: snapshot.finkMode },
          parsed[4],
          snapshot.cases.cutoff,
          controller.signal,
          parsed[5],
          parsed[6],
          parsed[7],
        )
      } catch {
        if (current !== generation) return
        if (parsed[4] === 'latest') history.replaceState(null, '', fragment.split('&fink=')[0])
        error.textContent =
          parsed[4] === 'latest'
            ? 'No saved lookup is available for this report.'
            : 'Saved lookup unavailable. Check the report, revision and local evidence.'
      }
      if (current !== generation) return
    }
    render(snapshot, parsed?.[2] ?? '', previous, parsed?.[3], saved, selection)
    if (warning) error.textContent = warning
    token = result.headers.get('x-import-token') ?? ''
    enableImport()
    status.textContent = message
    const focus =
      view.querySelector<HTMLElement>('#return') ??
      view.querySelector<HTMLElement>('#passage') ??
      view.querySelector<HTMLElement>('#decision') ??
      (saved && view.querySelector<HTMLElement>('#lookup')) ??
      view.querySelector('h1')!
    if (focus.id !== 'return') focus.tabIndex = -1
    focus.focus({ preventScroll: true })
    if (focus.id === 'passage') focus.scrollIntoView({ block: 'center' })
    else if (focus.id === 'return') focus.scrollIntoView({ block: 'nearest' })
    else if (
      (focus.id === 'lookup' && !message) ||
      (focus.id === 'decision' && matchMedia('(max-width: 850px)').matches)
    )
      focus.scrollIntoView({ block: 'start' })
    else window.scrollTo(0, 0)
  } catch {
    if (current !== generation) return
    controller.abort()
    view.replaceChildren(link('Open latest events', '/'))
    error.textContent = pin
      ? 'Assessment unavailable. Check the pinned lookup and report revision.'
      : unavailable
        ? 'Revision unavailable. Check that the local workspace is running and the saved evidence is intact.'
        : 'Could not load events. Check the local workspace and retry.'
    if (token) error.textContent += ' You can import the original file again.'
    status.textContent = ''
  }
}

async function refresh(target: Target, retry?: string) {
  if (writing || !token || target.report !== active) return
  const current = generation
  writing = true
  enableImport()
  error.textContent = ''
  status.textContent = retry ? 'Resuming the saved lookup…' : 'Requesting ZTF detections…'
  const notice = view.querySelector<HTMLElement>('#lookup .lookup-notice')
  if (notice) notice.textContent = status.textContent
  try {
    const result = await fetch('/api/fink', {
      ...request,
      method: 'POST',
      headers: { 'X-Import-Token': token, 'Content-Type': 'application/json' },
      body: JSON.stringify({ ...target, retain: true, operation: retry ? { retry } : 'refresh' }),
    })
    if (current !== generation) return
    if (!result.ok) {
      if (result.status === 403) error.textContent = 'Session expired. Reload the workspace to continue.'
      else if (result.status === 409)
        error.textContent =
          'Lookup busy or unavailable for this report. Check the saved view before retrying.'
      else throw Error()
      return
    }
    const data: { handle: string; retryAt: string | null } = await result.json()
    if (current !== generation) return
    if (!/^[a-f0-9]{32}$/.test(data.handle)) throw Error()
    const route = '#revision=' + target.revision + '&report=' + target.report + '&fink=' + data.handle
    if (data.handle !== retry && route !== location.hash) history.pushState(null, '', route)
    await load(
      data.retryAt && retry ? 'Please wait until ' + utc(data.retryAt) + ' before retrying.' : '',
    )
  } catch {
    if (current === generation)
      error.textContent = 'Lookup could not be confirmed. Open the last saved lookup to check progress.'
  } finally {
    if (current === generation) {
      status.textContent = ''
      if (notice) notice.textContent = error.textContent
    }
    writing = false
    enableImport()
  }
}

function diagnosis(reason: string) {
  const field = /^Invalid(CircularId|Subject|Body|Version|Format|CreatedOn|EditedOn|EventId)$/.exec(
    reason,
  )?.[1]
  if (field) return 'Check the ' + field[0].toLowerCase() + field.slice(1) + ' field in the Circular.'
  if (reason === 'EvaluationTooLarge')
    return 'This import would exceed the local replay limit. If you resubmitted a missing or damaged file, reopen the saved link to check whether the original revision is available again.'
  if (reason === 'TooLarge') return 'The Circular exceeds the extraction limits.'
  return 'Choose a non-empty UTF-8 JSON object with a decimal circularId.'
}

async function upload(file: File) {
  if (writing || !token) return
  const current = generation
  writing = true
  enableImport()
  error.textContent = ''
  status.textContent = 'Importing Circular…'
  try {
    if (file.size > 5 * 1024 * 1024) {
      error.textContent = 'Choose a file up to 5 MiB.'
      return
    }
    const result = await fetch('/api/import', {
      ...request,
      method: 'POST',
      headers: { 'X-Import-Token': token, 'Content-Type': 'application/json' },
      body: file,
    })
    if (current !== generation) return
    if (result.status === 403) {
      error.textContent = 'Session expired. Reload the workspace before importing.'
      return
    }
    if (result.status === 409) {
      error.textContent = 'An import is already in progress. Try again when it finishes.'
      return
    }
    const data: { revision: string; number: string; error: string } = await result.json()
    if (current !== generation) return
    if (result.status === 422) {
      error.textContent = 'Import rejected. ' + diagnosis(data.error)
      return
    }
    if (!result.ok || !/^[a-f0-9]{32}$/.test(data.revision) || !decimal.test(data.number)) throw Error()
    history.pushState(null, '', '#revision=' + data.revision)
    await load('GCN ' + data.number + ' saved.')
  } catch {
    if (current === generation)
      error.textContent = 'Import could not be confirmed. Check latest events before trying again.'
  } finally {
    if (current === generation) status.textContent = ''
    writing = false
    enableImport()
  }
}

open.addEventListener('click', () => picker.click())
picker.addEventListener('change', () => {
  const file = picker.files?.[0]
  picker.value = ''
  if (file) void upload(file)
})
window.addEventListener('hashchange', () => void load())
// Checking an unchanged publication leaves two identical pinned URLs.
// Back then changes only the history state, with no hashchange to reload.
window.addEventListener('popstate', () => {
  const root = view.querySelector<HTMLElement>('.case-view')
  if (root) savedCaseLink(root)?.focus()
})
window.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape') return
  const decision = view.querySelector<HTMLAnchorElement>('#close-decision')
  if (decision) decision.click()
  else if (history.state?.fromList && history.state.fromList < history.length)
    history.go(-history.state.fromList)
  else view.querySelector<HTMLAnchorElement>('#close-event')?.click()
})
void load()
