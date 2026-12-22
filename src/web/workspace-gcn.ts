import './workspace-gcn.css'
import { decimal, el, fold, link, utc } from './workspace-dom'

type DocumentRequest = { number: string; version: string | null }
type Attempt = {
  request: { circular: DocumentRequest } | { archive: 'first' | 'second' }
  receivedAt: string
  revalidatedFrom: string | null
  outcome:
    | { published: { version: string | null; repeated: boolean; conflict: boolean } }
    | { pending: { receipt: string | null } }
    | { failed: keyof typeof failures | { server: number } }
    | { rejected: string }
    | { page: { numbers: string[] } }
}
type Mode = 'live' | 'synthetic' | 'offline'
type Snapshot = {
  run: {
    id: string
    mode: Mode
    startedAt: string
    selected: string[]
    discovery: boolean
    progress: keyof typeof progress
    limit: keyof typeof limits | null
    revision: string | null
    attempts: Attempt[]
  }
  retryAt: string | null
  lastSuccessAt: string | null
  boundary: keyof typeof boundaries | null
  lastComplete: { numbers: string[]; checkedAt: string } | null
  trackedCount: number
  pendingCount: number
  gapCount: number
  pending: DocumentRequest[]
}
export type Gcn = { mode: Mode; snapshot: Snapshot | null }
export type GcnCommand = {
  mode: Mode
  operation: 'discover' | { import: string[] } | { resume: string }
}

const progress = {
  pending: 'In progress or interrupted',
  complete: 'Action complete',
  partial: 'Partial results',
  deferred: 'Retry deferred',
  stopped: 'Import stopped',
}
const limits = {
  documents: 'Ten reports requested. Resume to continue.',
  tracking: 'Tracking limit reached. No more numbers can be added.',
  retries: 'Retry limit reached. Check the cause before starting a new request.',
  freshAction: 'Stopped requests need a new number selection or archive check.',
}
const boundaries = {
  interrupted: 'Archive check interrupted.',
  missingPage: 'An archive page is missing.',
  moving: 'The archive changed between checks.',
  missingAnchor: 'No overlap with the start of the previous window.',
  confirmAgain: 'Resume to confirm both pages are stable.',
  pendingDocuments: 'Archive reports are still pending.',
  complete: 'Both pages confirmed.',
}
const failures = {
  denied: 'Access denied',
  rateLimited: 'Rate limited',
  timeout: 'Request timed out',
  transport: 'Connection failed',
  format: 'Unexpected format or changed archive layout',
  redirect: 'Redirect blocked',
  pending: 'Provider still processing',
  provider: 'Provider could not supply this request',
  oversize: 'Response exceeds the size limit',
  evaluationTooLarge: 'Local replay limit reached',
  restricted: 'Storage restricted',
  uncovered: 'Outside available coverage',
}

function documentName(doc: DocumentRequest) {
  return 'GCN ' + doc.number + (doc.version ? ' · v' + doc.version : '')
}

function requestName({ request }: Attempt) {
  if ('circular' in request) return documentName(request.circular)
  return 'Archive page ' + (request.archive === 'first' ? '1' : '2')
}

function result({ outcome }: Attempt) {
  if ('failed' in outcome)
    return typeof outcome.failed === 'string'
      ? failures[outcome.failed]
      : 'Server error ' + outcome.failed.server
  if ('rejected' in outcome) {
    if (outcome.rejected === 'WrongVersion') return 'Wrong version returned'
    if (outcome.rejected === 'WrongIdentity') return 'Wrong Circular returned'
    return 'Rejected · ' + outcome.rejected
  }
  if ('pending' in outcome) return 'Publication was pending at receipt'
  if ('page' in outcome) return 'Numbers found · ' + outcome.page.numbers.join(', ')
  const { version, conflict, repeated } = outcome.published
  return [
    repeated ? 'Already saved' : 'Saved',
    version ? 'v' + version : 'version unknown',
    conflict ? 'conflicting reports' : '',
  ]
    .filter(Boolean)
    .join(' · ')
}

function attempts(items: Attempt[]) {
  const log = el('div', '', 'gcn-log')
  const problems = el('div', '', 'gcn-problems')
  let saved = 0
  let repeated = 0
  let conflicts = 0
  let rejected = 0
  let failed = 0
  let pending = 0
  for (const item of items) {
    const { outcome } = item
    const name = requestName(item)
    const description = result(item)
    const row = el('div')
    row.append(
      el('strong', name),
      el('span', description),
      el('small', utc(item.receivedAt) + (item.revalidatedFrom ? ' · Revalidated' : '')),
    )
    log.append(row)
    if ('published' in outcome) {
      if (outcome.published.repeated) repeated++
      else saved++
      if (outcome.published.conflict) conflicts++
      else continue
    } else if ('page' in outcome) continue
    else if ('rejected' in outcome) rejected++
    else if ('failed' in outcome) failed++
    else pending++
    problems.append(el('p', name + ' · ' + description))
  }
  // Identical bytes can earn a new receipt on the first verified public capture.
  const counts = [
    saved + (saved === 1 ? ' new receipt' : ' new receipts'),
    repeated + ' repeated',
    rejected + ' rejected',
    failed + ' failed',
  ]
  if (pending) counts.push(pending + ' pending at receipt')
  if (conflicts) counts.push(conflicts + (conflicts === 1 ? ' conflict' : ' conflicts'))
  return [el('p', counts.join(' · ')), problems, fold('Request history (' + items.length + ')', log)]
}

let warningHours = 24
function freshness(snapshot: Snapshot, signal: AbortSignal) {
  const info = el('div', '', 'gcn-time')
  const threshold = el('select')
  threshold.setAttribute('aria-label', 'Freshness warning')
  for (const n of [6, 12, 24, 48, 72]) {
    const option = el('option', 'Warn after ' + n + ' h')
    option.value = String(n)
    threshold.append(option)
  }
  threshold.value = String(warningHours)
  const times = [
    ['Last successful action', snapshot.lastSuccessAt],
    ['Last confirmed window', snapshot.lastComplete?.checkedAt],
  ] as const
  const lines = times.map(([title, time]) => {
    const line = el('div')
    line.append(el('strong', title), el('small', time ? utc(time) : 'None recorded'))
    info.append(line)
    return line
  })
  if (snapshot.lastComplete) info.append(el('small', 'GCN ' + snapshot.lastComplete.numbers.join(', ')))
  if (!snapshot.lastSuccessAt && !snapshot.lastComplete) return info
  info.append(threshold)
  let timer: number | undefined
  const hour = 3600000
  function age() {
    window.clearTimeout(timer)
    if (signal.aborted || document.hidden) return
    warningHours = Number(threshold.value)
    let delay = hour
    for (const [i, [, time]] of times.entries()) {
      if (!time) continue
      const milliseconds = Date.now() - Date.parse(time)
      const elapsed = milliseconds / hour
      delay = Math.min(delay, milliseconds < 0 ? -milliseconds : hour - (milliseconds % hour))
      const stale = elapsed >= warningHours
      const notice =
        elapsed < 0
          ? 'Check device clock'
          : (stale ? 'Out of date · ' : '') +
            (elapsed < 1 ? 'Under 1 h old' : Math.floor(elapsed) + ' h old')
      lines[i].querySelector('strong')!.textContent = times[i][0] + ' · ' + notice
      lines[i].classList.toggle('caution', stale || elapsed < 0)
    }
    if (Number.isFinite(delay)) timer = window.setTimeout(age, delay)
  }
  age()
  signal.addEventListener('abort', () => window.clearTimeout(timer), { once: true })
  document.addEventListener('visibilitychange', age, { signal })
  threshold.addEventListener('change', age)
  return info
}

function report(snapshot: Snapshot, signal: AbortSignal, resume: HTMLButtonElement) {
  const { run, boundary, pendingCount, gapCount, pending } = snapshot
  const panel = el('section', '', 'gcn-report')
  const top = el('div', '', 'gcn-top')
  const summary = el('div')
  const scope = run.selected.length
    ? 'GCN ' + run.selected.join(', ')
    : run.discovery
      ? 'Recent archive'
      : 'Resumed requests'
  summary.append(
    el('h2', progress[run.progress]),
    el('small', 'Current checkpoint · ' + scope + ' · Started ' + utc(run.startedAt)),
  )
  const incomplete =
    pendingCount > 0 || (boundary && boundary !== 'complete') || run.progress !== 'complete'
  if (incomplete)
    summary.append(
      el('small', 'Capture incomplete. Saved events include only published reports.', 'caution'),
    )
  top.append(summary)
  if (run.revision) {
    const saved = link('Open saved events →', '#revision=' + run.revision)
    saved.addEventListener('click', () => history.replaceState({ gcnReturn: saved.hash }, ''))
    top.append(saved)
  }
  panel.append(top)
  const [counts, problems, requests] = attempts(run.attempts)
  panel.append(counts, problems)
  if (run.limit) panel.append(el('p', limits[run.limit], 'caution'))
  if (snapshot.retryAt) panel.append(el('p', 'Retry from ' + utc(snapshot.retryAt), 'caution'))
  const status = el('div', '', 'gcn-status')
  status.append(
    el(
      'strong',
      snapshot.trackedCount +
        ' tracked · ' +
        pendingCount +
        ' pending · ' +
        gapCount +
        (gapCount === 1 ? ' report with gaps' : ' reports with gaps'),
    ),
  )
  if (pending.length) {
    const caption =
      pending.length < pendingCount ? 'Next ' + pending.length + ' requests' : 'Pending requests'
    const list = el('small', pending.map(documentName).join(', '))
    status.append(pending.length <= 3 ? list : fold(caption, list))
  }
  if (boundary) status.append(el('p', boundaries[boundary], boundary === 'complete' ? '' : 'caution'))
  if (incomplete) {
    status.append(
      el(
        'small',
        'Resume checks pending reports and restarts unfinished archive checks at page one. Stopped requests are skipped.',
      ),
      resume,
    )
  } else {
    status.append(
      fold(
        'Check for missing reports',
        el(
          'small',
          'Resume checks tracked numbers for missing versions and requests replacements when available.',
        ),
        resume,
      ),
    )
  }
  panel.append(status, freshness(snapshot, signal), requests, el('small', 'Action ' + run.id))
  return panel
}

export function gcnPanel(data: Gcn, signal: AbortSignal, send: (command: GcnCommand) => void) {
  const { mode, snapshot } = data
  const id = /^[0-9a-f]{32}$/
  if (
    !['live', 'synthetic', 'offline'].includes(mode) ||
    (snapshot &&
      (snapshot.run.mode !== mode ||
        !id.test(snapshot.run.id) ||
        (snapshot.run.revision !== null && !id.test(snapshot.run.revision))))
  )
    throw Error()
  const panel = el('div', '', 'gcn')
  panel.append(el('p', 'NASA · General Coordinates Network', 'eyebrow'), el('h1', 'Import Circulars'))
  const consent = el('input')
  consent.type = 'checkbox'
  consent.required = mode === 'live'
  if (mode === 'live') {
    const label = el('label', '', 'gcn-consent')
    label.append(consent, 'Allow requests to gcn.nasa.gov and save reports on this device.')
    panel.append(label)
  } else
    panel.append(
      el(
        'p',
        mode === 'synthetic'
          ? 'Synthetic data · No external requests'
          : 'Offline workspace · GCN requests are disabled.',
      ),
    )
  const notice = el(
    'small',
    'Each action requests up to 10 reports, including missing versions. Nothing runs automatically.',
  )
  panel.append(notice)
  function submit(operation: GcnCommand['operation']) {
    if (mode !== 'offline' && consent.reportValidity()) send({ mode, operation })
  }
  const grid = el('div', '', 'gcn-grid')
  const controls = el('div', '', 'gcn-actions')
  const form = el('form')
  const label = el('label', 'Circular numbers')
  const input = el('input')
  label.htmlFor = input.id = 'gcn-numbers'
  input.autocomplete = 'off'
  input.spellcheck = false
  input.placeholder = '44075, 44084'
  input.required = true
  const help = el('small', 'Separate up to 10 numbers with commas.')
  help.id = 'gcn-help'
  input.setAttribute('aria-describedby', help.id)
  const choose = el('button', 'Fetch numbers')
  form.append(label, help, input, choose)
  input.addEventListener('input', () => input.setCustomValidity(''))
  form.addEventListener('submit', (event) => {
    event.preventDefault()
    const ids = input.value.split(',').map((value) => value.trim())
    if (ids.length > 10 || !ids.every((value) => decimal.test(value))) {
      input.setCustomValidity('Enter 1 to 10 comma-separated numbers with 1 to 128 digits each.')
      input.reportValidity()
      return
    }
    submit({ import: ids })
  })
  const archive = el('section')
  const check = el('button', 'Check archive')
  check.addEventListener('click', () => submit('discover'))
  archive.append(
    el('h2', 'Recent archive'),
    el(
      'p',
      'Check the two newest pages with five entries each. This also retries pending reports and checks tracked numbers for edits.',
    ),
    check,
    el('small', 'A stable window cannot establish coverage of the full archive.'),
  )
  controls.append(form, archive)
  grid.append(controls)
  if (snapshot) {
    const resume = el('button', 'Resume')
    resume.addEventListener('click', () => submit({ resume: snapshot.run.id }))
    grid.append(report(snapshot, signal, resume))
  } else {
    const empty = el('section', '', 'gcn-intro')
    empty.append(
      el('h2', 'No GCN requests yet'),
      el(
        'p',
        'Choose Circular numbers or check the recent archive. Progress and any missing versions will appear here.',
      ),
      link('Open local events →', '/'),
    )
    grid.append(empty)
  }
  if (mode === 'offline') for (const b of grid.querySelectorAll('button')) b.disabled = true
  else for (const b of grid.querySelectorAll('button')) b.dataset.write = ''
  panel.append(grid)
  return panel
}
