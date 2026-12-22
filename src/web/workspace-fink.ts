import { coordinates, decimal, el, fold, link, request, utc } from './workspace-dom'

export type Target = { revision: string; report: string; mode: 'live' | 'synthetic' }
let warningHours = 24
type Query = { cone: { centreDeg: [string, string]; radiusArcsec: string } } | { history: string }
type Detection = {
  objectId: string
  candid: string
  row: number
  jd: string
  syntheticStartUtc: string | null
  band: string | null
  filterId: number
  raDeg: string
  decDeg: string
  mag: string
  sigmaMag: string | null
  metadata: Record<string, string>
}
type Origin =
  | { position: { claim: number } }
  | { named: { claim: number } }
  | { returned: { cone: number; page: number; row: number } }
type Page = {
  number: number
  state: 'last' | 'truncated' | 'more'
  receivedAt: string
  sha256: string
  objects: { objectId: string }[]
  detections: Detection[]
  quarantine: { row: number; field: string; reason: string }[]
  unknownFields: unknown[]
}
type Work = { query: Query; origins: Origin[]; pages: Page[]; nextPage: number | null }
type Row = { d: Detection; page: Page; history: number }
const failures = {
  timeout: 'Request timed out',
  rateLimited: 'Rate limited',
  denied: 'Access denied',
  provider: 'Provider error',
  pending: 'Processing pending',
  uncovered: 'Outside provider coverage',
  transport: 'Connection failed',
  redirect: 'Redirect blocked',
  format: 'Unsupported response',
  oversize: 'Response too large',
  restricted: 'Retention restricted',
  evaluationTooLarge: 'Ingestion limit reached',
}
const outcomes = {
  accepted: 'Received',
  empty: 'Empty response',
  partial: 'Partial response',
  truncated: 'Truncated response',
}
const progress = {
  complete: 'Requests complete',
  partial: 'Partial results',
  pending: 'More requests pending',
  deferred: 'Retry deferred',
  stopped: 'Lookup stopped',
}
const states = {
  unresolved: 'Open',
  incompleteCoverage: 'Open',
  unknownBand: 'Open',
  conflictingDetection: 'Conflict',
  ambiguous: 'Ambiguous',
  attached: 'Attached',
}
type Attempt = {
  handle: string
  query: Query
  page: number
  outcome: keyof typeof outcomes | { failed: keyof typeof failures | { server: number } }
  receivedAt: string
  sha256: string | null
  revalidatedFrom: string | null
}
type Result = {
  handle: string
  revision: string
  mode: Target['mode']
  startedAt: string
  cutoff: string
  receivedAt: string | null
  lastSuccessAt: string | null
  progress: keyof typeof progress
  retryAt: string | null
  attempts: Attempt[]
  assessmentLimited: boolean
  counts: { accepted: number; repeated: number; conflicted: number; rejectedRows: number }
  previousVariants: {
    revision: string
    reportSha256: string
    handle: string
    candid: string
    row: number
  }[]
  evaluation: {
    scope: { reportSha256: string; reportCutoff: string; policy: string }
    requests: Work[]
    conflictingCandids: string[]
    pendingFollowups: unknown[]
    attachments: {
      origin: { claim: number }
      state: keyof typeof states
      reason: string
      possible: string[]
    }[]
    spatial: {
      history: number
      cone: number
      page: number
      row: number
      separationArcsec: number
      inside: boolean
      candidate: boolean
      candid: string
    }[]
  }
}
export type Saved = { data: Result; rows: Row[]; selection?: number; signal: AbortSignal }

export function route(target: Target, handle: string) {
  return '#revision=' + target.revision + '&report=' + target.report + '&fink=' + handle
}

export function lookupKey(data: Result) {
  return [data.revision, data.evaluation.scope.reportSha256, data.handle, data.cutoff].join('/')
}

export function receiptLabel(data: Result) {
  return data.receivedAt
    ? 'Last usable response · ' + utc(data.receivedAt)
    : 'No usable response · Started ' + utc(data.startedAt)
}

export async function readLookup(
  target: Target,
  handle: string,
  cutoff: string,
  signal: AbortSignal,
  kind?: string,
  index?: string,
  candid?: string,
): Promise<Saved> {
  const response = await fetch('/api/fink/' + target.revision + '/' + target.report + '/' + handle, {
    ...request,
    signal,
  })
  if (!response.ok) throw Error()
  const data: Result = await response.json()
  const { scope, requests } = data.evaluation
  if (
    data.revision !== target.revision ||
    scope.reportSha256 !== target.report ||
    data.mode !== target.mode ||
    scope.reportCutoff !== cutoff ||
    !/^[0-9a-f]{32}$/.test(data.handle) ||
    (handle !== 'latest' && data.handle !== handle)
  )
    throw Error()
  const rows: Row[] = []
  for (const [history, work] of requests.entries())
    for (const page of work.pages)
      for (const d of page.detections) {
        if (
          typeof d.candid !== 'string' ||
          !decimal.test(d.candid) ||
          !/^ZTF[A-Za-z0-9]{1,125}$/.test(d.objectId) ||
          !('history' in work.query) ||
          work.query.history !== d.objectId
        )
          throw Error()
        rows.push({ d, page, history })
      }
  let selection = index === undefined ? undefined : Number(index)
  if (kind === 'row') {
    // A witness identifies a raw response row, not a row in the combined
    // selector. Page numbers restart for each object and row numbers for
    // each page. The receipt handle identifies the original attempt.
    const attempt = data.attempts.find((a) => a.handle === handle)
    if (!attempt || !('history' in attempt.query)) throw Error()
    const object = attempt.query.history
    selection = rows.findIndex(
      ({ page, d }) =>
        page.number === attempt.page &&
        page.sha256 === attempt.sha256 &&
        d.objectId === object &&
        d.row === Number(index) &&
        d.candid === candid,
    )
  }
  if (selection !== undefined && (!rows[selection] || rows[selection].d.candid !== candid)) throw Error()
  return { data, rows, selection, signal }
}

function parameters(query: Query) {
  if ('history' in query) return query.history
  return coordinates(query.cone.centreDeg) + ' · ' + query.cone.radiusArcsec + '″'
}

function description(query: Query) {
  return ('history' in query ? 'History · ' : 'Cone · ') + parameters(query)
}

function outcome({ outcome }: Attempt) {
  if (typeof outcome === 'string') return outcomes[outcome]
  return typeof outcome.failed === 'string'
    ? failures[outcome.failed]
    : 'Server error ' + outcome.failed.server
}

// The journal can hold thousands of rows. Keep just a window of choices and
// the selected evidence in the DOM. An index distinguishes repeated keys.
export function inspect<T>(
  name: string,
  items: T[],
  label: (item: T) => string,
  show: (item: T) => HTMLElement,
  initial = 0,
  onChange?: (index: number) => void,
) {
  const panel = el('div', '', 'lookup-inspect')
  const result = el('div')
  const controls = el('div', '', 'lookup-pager')
  const menu = el('select')
  menu.setAttribute('aria-label', name)
  const before = el('button', '‹')
  const after = el('button', '›')
  const size = 40
  let start = 0
  function select(index: number, change = true) {
    start = Math.floor(index / size) * size
    menu.replaceChildren()
    for (const [offset, item] of items.slice(start, start + size).entries()) {
      const option = el('option', start + offset + 1 + ' · ' + label(item))
      option.value = String(start + offset)
      menu.append(option)
    }
    menu.value = String(index)
    before.disabled = start === 0
    after.disabled = start + size >= items.length
    result.replaceChildren(show(items[index]))
    if (change) onChange?.(index)
  }
  if (items.length > size) {
    before.setAttribute('aria-label', 'Previous group of ' + name)
    after.setAttribute('aria-label', 'Next group of ' + name)
    before.onclick = () => select(start - size)
    after.onclick = () => select(start + size)
    controls.append(before, menu, after)
  } else if (items.length > 1) controls.append(menu)
  menu.onchange = () => select(Number(menu.value))
  select(initial, false)
  panel.append(controls, result)
  return panel
}

function origin(source: Origin) {
  if ('returned' in source)
    return (
      'Cone ' +
      (source.returned.cone + 1) +
      ' · page ' +
      source.returned.page +
      ' · row ' +
      (source.returned.row + 1)
    )
  if ('named' in source) return 'Named in claim ' + (source.named.claim + 1)
  return 'Position in claim ' + (source.position.claim + 1)
}

function journal(data: Result) {
  const { evaluation, attempts, counts } = data
  const details = fold(
    'Requests and receipts · ' + attempts.length + (attempts.length === 1 ? ' attempt' : ' attempts'),
  )
  const totals = data.assessmentLimited
    ? []
    : [counts.accepted + ' accepted', counts.repeated + ' repeated']
  totals.push(counts.conflicted + ' conflicting IDs', counts.rejectedRows + ' rejected rows')
  details.append(
    el('p', totals.join(' · ')),
    el('small', 'Started ' + utc(data.startedAt) + ' · ' + evaluation.scope.policy),
  )
  if (attempts.length)
    details.append(
      inspect(
        'Request attempts',
        attempts,
        outcome,
        (attempt) => {
          const record = el('div')
          record.append(
            el('p', description(attempt.query) + ' · page ' + attempt.page),
            el('small', outcome(attempt) + ' · ' + utc(attempt.receivedAt)),
          )
          if (attempt.revalidatedFrom) record.append(el('small', 'Revalidated saved bytes'))
          if (attempt.sha256)
            record.append(el('small', 'Response SHA-256 · ' + attempt.sha256, 'anchor'))
          return record
        },
        attempts.length - 1,
      ),
    )
  details.append(
    inspect(
      'Lookup requests',
      evaluation.requests,
      (w) => description(w.query),
      (work) => {
        const record = el('div')
        record.append(
          el('p', description(work.query)),
          el('small', work.origins.slice(0, 5).map(origin).join(' · ')),
        )
        if (work.origins.length > 5)
          record.append(el('small', 'Showing 5 of ' + work.origins.length + ' origins'))
        if (work.nextPage) record.append(el('small', 'Missing page ' + work.nextPage, 'caution'))
        if (work.pages.length)
          record.append(
            inspect(
              'Response pages',
              work.pages,
              (p) => 'Page ' + p.number,
              (p) => {
                const info = el('div')
                info.append(
                  el(
                    'small',
                    'Page ' +
                      p.number +
                      ' · ' +
                      utc(p.receivedAt) +
                      ' · ' +
                      p.unknownFields.length +
                      ' unrecognized fields',
                  ),
                )
                if (p.objects.length)
                  info.append(el('small', p.objects.length + ' object rows · Names only'))
                if (p.state === 'truncated') info.append(el('small', 'Truncated response', 'caution'))
                if (p.quarantine.length)
                  info.append(
                    inspect(
                      'Rejected rows',
                      p.quarantine,
                      (q) => q.field,
                      (q) =>
                        el(
                          'small',
                          'Row ' + (q.row + 1) + ' · ' + q.field + ' · ' + q.reason,
                          'caution',
                        ),
                    ),
                  )
                return info
              },
            ),
          )
        return record
      },
    ),
  )
  return details
}

function measurement(data: Result, { d, page, history }: Row) {
  const box = el('div', '', 'measurement')
  const magnitude =
    d.mag + (d.sigmaMag === null ? ' mag · Uncertainty unknown' : ' ± ' + d.sigmaMag + ' mag')
  const band = d.band ?? 'Unknown filter ' + d.filterId
  const title = el('h3', d.objectId)
  title.append(el('span', band + ' · ' + magnitude))
  box.append(title, el('p', 'Detection ' + d.candid, 'lookup-id'))
  if (data.evaluation.conflictingCandids.includes(d.candid)) {
    box.append(el('p', 'Conflicting detection fields or object identity', 'caution'))
    const witness = data.previousVariants.find((v) => v.candid === d.candid)
    if (
      witness &&
      /^[a-f0-9]{32}$/.test(witness.handle) &&
      /^[a-f0-9]{32}$/.test(witness.revision) &&
      /^[a-f0-9]{64}$/.test(witness.reportSha256)
    ) {
      box.append(
        link(
          'Earlier evidence · row ' + (witness.row + 1),
          route(
            { revision: witness.revision, report: witness.reportSha256, mode: data.mode },
            witness.handle,
          ) +
            '&row=' +
            witness.row +
            '&candid=' +
            witness.candid,
        ),
      )
    }
  }
  box.append(
    el('small', 'JD ' + d.jd + ' · Scale unverified'),
    el('small', coordinates([d.raDeg, d.decDeg])),
  )
  if (data.mode === 'synthetic' && d.syntheticStartUtc)
    box.append(el('small', 'Simulated start · ' + utc(d.syntheticStartUtc)))
  if (!data.assessmentLimited) {
    const comparisons = data.evaluation.spatial.filter(
      (s) => s.history === history && s.page === page.number && s.row === d.row,
    )
    if (comparisons.length)
      box.append(
        inspect(
          'Cone comparisons',
          comparisons,
          (s) => 'Cone ' + (s.cone + 1),
          (s) => {
            const match = el('div')
            match.append(
              el(
                'p',
                (s.candidate ? 'Positional candidate' : s.inside ? 'Centre inside' : 'Centre outside') +
                  ' · ' +
                  s.separationArcsec.toFixed(4) +
                  '″',
                'distance',
              ),
              el('small', description(data.evaluation.requests[s.cone].query)),
            )
            return match
          },
        ),
      )
  }
  const url = new URL('https://api.ztf.fink-portal.org/api/v1/cutouts')
  url.search = new URLSearchParams({
    objectId: d.objectId,
    candid: d.candid,
    kind: 'Science',
  }).toString()
  const source = link('Fink science cutout ↗', url.href)
  source.target = '_blank'
  source.rel = 'noopener noreferrer'
  const external = el('div', '', 'lookup-external')
  external.append(source, el('small', 'Unverified image'))
  box.append(external)
  const evidence = fold(
    'Detection evidence',
    el(
      'small',
      'Request ' +
        (history + 1) +
        ' · page ' +
        page.number +
        ' · row ' +
        (d.row + 1) +
        ' · ' +
        utc(page.receivedAt),
    ),
    el('small', 'Response SHA-256 · ' + page.sha256, 'anchor'),
  )
  const metadata = Object.entries(d.metadata)
  evidence.append(
    el(
      'small',
      metadata.length ? 'Provider fields · No quality cuts applied' : 'Sign and quality unknown',
    ),
  )
  for (const [key, value] of metadata) evidence.append(el('small', key + ' · ' + value))
  box.append(evidence)
  return box
}

function results(target: Target, saved: Saved) {
  const { data, rows, selection } = saved
  const { evaluation, assessmentLimited } = data
  const group = el('div', '', 'lookup-results')
  const summary = el('div', '', 'lookup-summary')
  const warning = (text: string) => summary.append(el('p', text, 'caution'))
  const last = data.attempts.at(-1)
  const limited = data.progress !== 'complete'
  summary.append(
    el(
      'h3',
      assessmentLimited ? 'Assessment stopped' : progress[data.progress],
      limited || assessmentLimited ? 'caution' : '',
    ),
    el('small', receiptLabel(data)),
  )
  const failed = data.attempts.filter((a) => typeof a.outcome !== 'string')
  if (failed.length)
    summary.append(
      inspect(
        'Failed attempts',
        failed,
        outcome,
        (a) =>
          el(
            'p',
            (a === last ? '' : 'Earlier attempt · ') +
              outcome(a) +
              ' · Page ' +
              a.page +
              ' · ' +
              description(a.query) +
              ' · ' +
              utc(a.receivedAt),
            'caution',
          ),
        failed.length - 1,
      ),
    )
  const missing = evaluation.requests.filter((work) => work.nextPage !== null)
  if (missing.length)
    summary.append(
      inspect(
        'Missing pages',
        missing,
        (work) => description(work.query),
        (work) => el('p', 'Missing page ' + work.nextPage + ' · ' + description(work.query), 'caution'),
      ),
    )
  if (data.attempts.some((a) => a.outcome === 'truncated')) warning('Truncated response')
  if (data.retryAt && data.progress === 'deferred') warning('Retry from ' + utc(data.retryAt))
  if (assessmentLimited) warning('Assessment limit reached. Only the received evidence is available.')
  else {
    const empty = data.attempts.filter((a) => a.outcome === 'empty')
    if (empty.length) {
      const label = ({ query, page }: Attempt) =>
        ('history' in query ? 'Empty history page ' : 'Empty cone page ') +
        page +
        ' · ' +
        parameters(query)
      summary.append(inspect('Empty pages', empty, label, (a) => el('p', label(a))))
    }
    const candidates = new Set(evaluation.spatial.filter((s) => s.candidate).map((s) => s.candid))
    if (candidates.size)
      summary.append(
        el(
          'p',
          candidates.size + ' positional candidate' + (candidates.size > 1 ? 's' : ''),
          'candidate-count',
        ),
      )
    else if (evaluation.spatial.length)
      summary.append(el('p', 'No positional candidates among assessed rows.'))
    if (evaluation.pendingFollowups.length)
      warning(evaluation.pendingFollowups.length + ' cone follow-ups pending')
    if (evaluation.attachments.length)
      summary.append(
        inspect(
          'Reported measurements',
          evaluation.attachments,
          (a) => 'Claim ' + (a.origin.claim + 1),
          (a) => {
            const content = el('div', '', a.state === 'attached' ? 'attachment' : 'attachment caution')
            content.append(
              el('p', 'Attachment · ' + states[a.state]),
              el('small', a.reason),
              link(
                'Reported measurement · Claim ' + (a.origin.claim + 1),
                '#revision=' +
                  target.revision +
                  '&report=' +
                  target.report +
                  '&source=' +
                  a.origin.claim,
              ),
            )
            return content
          },
        ),
      )
  }
  if (data.counts.conflicted) warning(data.counts.conflicted + ' conflicting IDs')
  if (data.counts.rejectedRows) warning(data.counts.rejectedRows + ' rejected rows')
  summary.append(
    el(
      'small',
      'Survey coverage and public availability are unknown.' +
        (evaluation.spatial.length && !assessmentLimited
          ? ' Position alone cannot confirm an association.'
          : ''),
    ),
  )
  if (data.lastSuccessAt) {
    const success = data.lastSuccessAt
    summary.append(el('small', 'Last completed · ' + utc(success)))
    if (target.mode === 'live') {
      const age = el('small')
      const threshold = el('select')
      for (const hours of [6, 12, 24, 48, 72]) {
        const option = el('option', 'Warn after ' + hours + ' hours')
        option.value = String(hours)
        threshold.append(option)
      }
      threshold.setAttribute('aria-label', 'Freshness warning')
      threshold.value = String(warningHours)
      const { signal } = saved
      const hour = 3600000
      const completed = Date.parse(success)
      let timer: number | undefined
      function updateAge() {
        window.clearTimeout(timer)
        if (document.hidden || signal.aborted) return
        const elapsed = Date.now() - completed
        const hours = elapsed / hour
        warningHours = Number(threshold.value)
        const stale = hours >= warningHours
        age.className = stale ? 'caution' : ''
        age.textContent =
          hours < 0
            ? 'Check the device clock.'
            : (stale ? 'Out of date · ' : '') +
              (hours < 1 ? 'Less than an hour old' : Math.floor(hours) + ' h old')
        // Every warning threshold is a whole number of hours since the
        // saved receipt. Only recompute the local label at its next change.
        const delay = elapsed < 0 ? Math.min(-elapsed, hour) : hour - (elapsed % hour)
        if (Number.isFinite(delay)) timer = window.setTimeout(updateAge, delay)
      }
      signal.addEventListener('abort', () => window.clearTimeout(timer), { once: true })
      document.addEventListener('visibilitychange', updateAge, { signal })
      threshold.addEventListener('change', updateAge, { signal })
      updateAge()
      summary.append(age, fold('Freshness warning', threshold))
    }
  } else summary.append(el('small', 'No complete request set recorded.'))
  group.append(summary)
  const base = route(target, data.handle)
  let current = selection ?? 0
  function pin(index: number) {
    const url = base + '&d=' + index + '&candid=' + rows[index].d.candid
    if (location.hash === url) return
    if (index === current) history.replaceState(null, '', url)
    else history.pushState(null, '', url)
    current = index
  }
  if (rows.length) {
    const detail = el('div', '', 'lookup-row')
    detail.append(
      el('small', rows.length + ' detection ' + (rows.length === 1 ? 'row' : 'rows') + ' · ZTF / Fink'),
      inspect(
        'ZTF detections',
        rows,
        (r) => r.d.candid,
        (r) => measurement(data, r),
        selection ?? 0,
        pin,
      ),
    )
    group.append(detail)
  }
  if (selection !== undefined) pin(selection)
  else if (location.hash !== base) history.replaceState(null, '', base)
  return group
}

export function lookup(
  target: Target,
  number: string,
  cones: number,
  named: number,
  saved: Saved | undefined,
  send: (retry?: string) => void,
) {
  const panel = el('section', '', 'lookup')
  panel.id = 'lookup'
  panel.setAttribute('aria-label', 'Fink lookup')
  const top = el('div', '', 'lookup-top')
  const heading = el('div')
  const title = el('h2', 'ZTF detections')
  const live = target.mode === 'live'
  title.append(el('span', live ? 'Fink' : 'Fink · Synthetic'))
  heading.append(
    title,
    el(
      'small',
      [
        'GCN ' + number,
        cones ? cones + ' eligible ' + (cones === 1 ? 'position' : 'positions') : '',
        named ? named + ' named ' + (named === 1 ? 'object' : 'objects') : '',
      ]
        .filter(Boolean)
        .join(' · '),
    ),
  )
  const actions = el('div', '', 'lookup-actions')
  const consent = el('input')
  consent.type = 'checkbox'
  consent.required = live
  function action(label: string, retry?: string) {
    const button = el('button', label)
    button.dataset.write = 'true'
    button.onclick = () => {
      if (!live || consent.reportValidity()) send(retry)
    }
    return button
  }
  actions.append(link('Open last saved', route(target, 'latest')))
  if (saved && ['pending', 'deferred'].includes(saved.data.progress))
    actions.append(action('Retry', saved.data.handle))
  actions.append(action('Refresh'))
  top.append(heading, actions)
  panel.append(top)
  if (live) {
    const permit = el('label')
    permit.append(
      consent,
      'I have permission to send these positions and object IDs to Fink and store the replies locally.',
    )
    panel.append(permit)
  } else panel.append(el('small', 'Offline simulation · Temporary storage'))
  panel.append(el('small', '', 'lookup-notice'))
  if (saved) {
    const key = '&lookup=' + lookupKey(saved.data)
    const choices = el('div', '', 'assess-actions')
    choices.append(
      link('Assess this lookup', '#revision=' + target.revision + key),
      link('Assess with latest reports', '#revision=latest' + key),
      el('small', 'Use only these saved replies. No new request.'),
    )
    panel.append(results(target, saved), choices, journal(saved.data))
    for (const action of choices.querySelectorAll('a')) {
      if (history.state?.lookup === location.hash && history.state.assess === action.hash)
        action.id = 'return'
      action.addEventListener('click', () =>
        history.replaceState({ lookup: location.hash, assess: action.hash }, ''),
      )
    }
  }
  return panel
}
