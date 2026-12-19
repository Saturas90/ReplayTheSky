import './workspace.css'

type Span = { field: string; role: string; start: number; end: number; text: string }
type Reading = {
  kind: string
  target: string | null
  detail:
    | null
    | { reason: string }
    | {
        raDeg: number
        decDeg: number
        frame: string | null
        radiusArcsec: number | null
        approximate: boolean
        confidencePercent: number | null
      }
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
  receivedAt: string
  createdOn: string | null
  editedOn: string | null
  sha256: string
  payloadSha256: string
  groupHint: string | null
  hasAlternatives: boolean
  claims: Reading[]
  gaps: string[]
}

type Cases = {
  mode: string
  cutoff: string
  extractor: string
  reports: Circular[]
  triggerDiscrepancies: string[]
}

type Snapshot = { revision: string; cases: Cases } | { revision: null; cases: null }

const view = document.querySelector<HTMLElement>('#view')!
const error = document.querySelector<HTMLElement>('#error')!
const status = document.querySelector<HTMLElement>('#status')!
const events = document.querySelector<HTMLAnchorElement>('#events')!
const picker = document.querySelector<HTMLInputElement>('#file')!
const open = document.querySelector<HTMLButtonElement>('#import')!
const empty = document.querySelector<HTMLTemplateElement>('#empty')!
const request = { mode: 'same-origin', cache: 'no-store', redirect: 'error' } as const
const decimal = /^[0-9]{1,128}$/
let generation = 0
let pendingRead: AbortController | undefined
let token = ''
let active = ''
let writing = false

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text = '', className = '') {
  const node = document.createElement(tag)
  if (className) node.className = className
  if (text) node.textContent = text
  return node
}

function link(name: string, href: string, style = '') {
  const a = el('a', name, style)
  a.href = href
  return a
}

function utc(value: string | null) {
  return value ? value.replace('T', ' ').replace(/Z$/, ' UTC') : 'Unknown'
}

function fold(title: string, ...content: HTMLElement[]) {
  const section = el('details')
  section.append(el('summary', title), ...content)
  return section
}

function list(items: string[]) {
  const ul = el('ul')
  for (const item of items) ul.append(el('li', item))
  return ul
}

function source(span: Span) {
  return el('small', `${span.field} · UTF-8 bytes [${span.start}, ${span.end})`, 'anchor')
}

function interpretation({ detail, kind }: Reading) {
  if (!detail) return ''
  if ('reason' in detail) return detail.reason
  if ('raDeg' in detail) {
    const radius =
      detail.radiusArcsec === null
        ? 'Radius unknown'
        : `Radius ${detail.approximate ? '≈ ' : ''}${detail.radiusArcsec}″`
    const confidence =
      detail.confidencePercent === null
        ? 'confidence unknown'
        : detail.confidencePercent + '% confidence'
    return [
      detail.frame ?? 'Frame unknown',
      `RA ${detail.raDeg}°`,
      `Dec ${detail.decDeg}°`,
      radius,
      confidence,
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

function reading(claim: Reading) {
  const section = el('section', '', 'claim')
  const heading = el('h3', labels.get(claim.kind) ?? claim.kind)
  if (claim.target) heading.append(el('span', claim.target))
  section.append(heading)
  const detail = interpretation(claim)
  if (detail) section.append(el('p', detail))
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

function provenance(report: Circular, cases: Cases) {
  const aside = el('aside')
  const info = el('dl')
  for (const [label, value] of [
    ['Received locally', utc(report.receivedAt)],
    ['Published', utc(report.createdOn)],
    ['Edited', utc(report.editedOn)],
    ['Version', report.version ?? 'Unknown'],
    ['Archive group hint', report.groupHint?.trim() ? report.groupHint : 'Unknown'],
    ['Extractor', cases.extractor],
  ])
    info.append(el('dt', label), el('dd', value))
  const ids = el('dl')
  ids.append(
    el('dt', 'File SHA-256'),
    el('dd', report.sha256),
    el('dt', 'Publication SHA-256'),
    el('dd', report.payloadSha256),
  )
  aside.append(el('h2', 'Source record'), info)
  if (decimal.test(report.number)) {
    const archive = link(
      'GCN Circular ' + report.number,
      'https://gcn.nasa.gov/circulars/' + report.number,
      'archive',
    )
    archive.target = '_blank'
    archive.rel = 'noopener noreferrer'
    aside.append(archive, el('small', 'External archive · May include later edits'))
  }
  aside.append(fold('File and publication digests', ids))
  if (report.gaps.length)
    aside.append(fold('Extraction gaps (' + report.gaps.length + ')', list(report.gaps)))
  return aside
}

function evidence(report: Circular, cases: Cases) {
  view.append(
    el('p', 'GCN Circular ' + report.number, 'eyebrow'),
    el('h1', report.subject?.trim() ? report.subject : 'Untitled report'),
  )
  if (report.hasAlternatives)
    view.append(
      el('p', 'Alternative texts exist for this record. No single version has been chosen.', 'warning'),
    )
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
  for (const claim of report.claims) {
    const item = reading(claim)
    if (['event', 'instrument', 'reference'].includes(claim.kind)) names.push(item)
    else claims.append(item)
  }
  if (names.length) {
    const details = fold('Names, instruments and citations (' + names.length + ')', ...names)
    details.open = names.length === report.claims.length
    claims.append(details)
  }
  if (!report.claims.length) {
    claims.append(el('p', 'No supported claims were extracted.', 'warning'))
    if (report.gaps.length) claims.append(list(report.gaps))
  }
  columns.append(claims, provenance(report, cases))
  view.append(columns)
}

function render(snapshot: Snapshot, selected: string, previous: string) {
  const { revision, cases } = snapshot
  if (!cases) {
    view.append(empty.content.cloneNode(true))
    document.querySelector('#choose')!.addEventListener('click', () => open.click())
    return
  }
  if (
    cases.mode !== 'strict-received' ||
    !cases.reports.every((r) => decimal.test(r.number) && /^[a-f0-9]{64}$/.test(r.sha256))
  )
    throw Error()
  const route = '#revision=' + revision
  const report = cases.reports.find((r) => r.sha256 === selected)
  events.href = route
  active = report?.sha256 ?? ''
  if (selected && !report) {
    history.replaceState(null, '', route)
    error.textContent = 'Report unavailable in this revision.'
  }
  const bar = el('div', '', 'bar')
  if (report) bar.append(link('← Events', route))
  bar.append(
    el('span', 'Revision ' + revision.slice(0, 8), 'revision'),
    el('span', 'Received by ' + utc(cases.cutoff)),
    link('Latest events', '/'),
  )
  view.append(bar)
  if (cases.triggerDiscrepancies.length) {
    view.append(
      el('p', 'Conflicting trigger times in this revision', 'warning'),
      list(cases.triggerDiscrepancies),
    )
  }
  if (report) {
    evidence(report, cases)
    return
  }
  view.append(
    el('h1', 'Events'),
    el('p', 'Each entry opens one saved Circular. Reports keep their own wording and source record.'),
  )
  const rows = el('ul', '', 'rows')
  for (const item of cases.reports) {
    const row = link('', route + '&report=' + item.sha256)
    row.append(
      el('b', 'GCN ' + item.number),
      el('span', item.subject?.trim() ? item.subject : 'Untitled report'),
      el('small', item.version === null ? 'Version unknown' : 'Version ' + item.version),
      el('small', 'Received ' + utc(item.receivedAt)),
    )
    if (item.hasAlternatives) row.append(el('small', 'Alternative text', 'warning'))
    const li = el('li')
    li.append(row)
    rows.append(li)
    if (item.sha256 === previous) row.id = 'return'
  }
  view.append(rows)
}

function enableImport() {
  open.disabled = !token || writing
  const choose = document.querySelector<HTMLButtonElement>('#choose')
  if (choose) choose.disabled = open.disabled
}

async function load(message = '') {
  const current = ++generation
  pendingRead?.abort()
  const controller = new AbortController()
  pendingRead = controller
  const previous = active
  active = token = ''
  enableImport()
  events.href = '/'
  view.replaceChildren()
  error.textContent = ''
  status.textContent = 'Opening events…'
  const fragment = location.hash
  let unavailable = Boolean(fragment)
  const parsed = /^#revision=([0-9a-f]{32})(?:&report=([0-9a-f]{64}))?$/.exec(fragment)
  try {
    if (fragment && !parsed) {
      history.replaceState(null, '', '/')
      throw Error()
    }
    const result = await fetch('/api/events' + (parsed ? '/' + parsed[1] : ''), {
      ...request,
      signal: controller.signal,
    })
    if (current !== generation) return
    if (result.status === 404) {
      unavailable = true
      token = result.headers.get('x-import-token') ?? ''
      enableImport()
    }
    if (!result.ok) throw Error()
    const snapshot: Snapshot = await result.json()
    if (current !== generation) return
    if (parsed && snapshot.revision !== parsed[1]) throw Error()
    if (snapshot.revision !== null && !/^[0-9a-f]{32}$/.test(snapshot.revision)) throw Error()
    if (!parsed && snapshot.revision) history.replaceState(null, '', '#revision=' + snapshot.revision)
    render(snapshot, parsed?.[2] ?? '', previous)
    token = result.headers.get('x-import-token') ?? ''
    enableImport()
    status.textContent = message
    const focus = view.querySelector<HTMLElement>('#return') ?? view.querySelector('h1')!
    if (focus.tagName === 'H1') focus.tabIndex = -1
    focus.focus({ preventScroll: true })
    if (focus.id === 'return') focus.scrollIntoView({ block: 'nearest' })
    else window.scrollTo(0, 0)
  } catch {
    if (current !== generation) return
    view.replaceChildren(link('Open latest events', '/'))
    error.textContent = unavailable
      ? 'Revision unavailable. Check that the local workspace is running and the saved evidence is intact.'
      : 'Could not load events. Check the local workspace and retry.'
    if (token) error.textContent += ' You can import the original file again.'
    status.textContent = ''
  } finally {
    if (pendingRead === controller) pendingRead = undefined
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
    const data: { revision: string; number: string; error: string } = await result.json()
    if (current !== generation) return
    if (result.status === 422) {
      error.textContent = 'Import rejected. ' + diagnosis(data.error)
      return
    }
    if (!result.ok || !/^[a-f0-9]{32}$/.test(data.revision) || !decimal.test(data.number)) throw Error()
    history.pushState(null, '', '#revision=' + data.revision)
    await load('GCN ' + data.number + ' saved. Select an entry to inspect the evidence.')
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
void load()
