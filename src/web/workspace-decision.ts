import type { Anchor, Received } from './workspace'
import { coordinates, el, link, reportId, reportRoute, utc } from './workspace-dom'
import { inspect, route } from './workspace-fink'

export const states = {
  supported: 'Supported',
  proposed: 'Proposed',
  disputed: 'Disputed',
  unresolved: 'Unresolved',
  rejectedUnderCircle: 'Outside circle',
  withdrawn: 'Withdrawn',
}
const timing = {
  beforeAllTriggers: 'Prior activity · Before all triggers',
  afterAllTriggers: 'Potential follow-up · After all triggers',
  unresolved: 'Timing unresolved',
}
type LookupRow = {
  history: number
  cone: number
  page: number
  row: number
  candid: string
  queried: Anchor
  conflict: boolean
}
type Observation = LookupRow & {
  position: Anchor
  separationArcsec: number
  inside: boolean
  timing: keyof typeof timing
  rivals: { position: Anchor; separationArcsec: number; overlap: boolean }[]
}
export type Decision = {
  at: string
  caseId: string
  event: string
  object: string
  state: keyof typeof states
  reason: string
  support: Anchor[]
  opposition: Anchor[]
  conflicts: number[]
  conflictPassages: ({ claim: Anchor } | { withdrawal: number })[]
  replacements: number[]
  triggers: Anchor[]
  withdrawals: { report: number; support: Anchor }[]
  observations: Observation[]
  uncompared: LookupRow[]
}

export function citation(
  snapshot: Received,
  index: number,
  claim?: number | 'withdrawal' | null,
  original?: NonNullable<Received['lookup']>,
) {
  const report = snapshot.cases.reports[index]
  const { number, version } = report
  // The lookup's bytes may differ from this edition's later representative.
  const sha256 = original?.evaluation.scope.reportSha256 ?? reportId(report)
  const { links, withdrawals } = snapshot.assessment
  const anchor =
    claim === null
      ? undefined
      : (claim ?? (links[index] ? 'discussion' : withdrawals[index] ? 'withdrawal' : undefined))
  const name = 'GCN ' + number + (version ? ' · v' + version : '')
  const ref = link(
    name,
    reportRoute(
      original?.revision ?? snapshot.revision,
      sha256,
      anchor,
      original && original.revision !== snapshot.revision ? undefined : snapshot.display,
    ),
    'citation',
  )
  ref.append(
    el('small', sha256.slice(0, 8) + (typeof claim === 'number' ? ' · Claim ' + (claim + 1) : '')),
  )
  return ref
}

function distance(arcsec: number) {
  return '≈ ' + (arcsec && arcsec < 0.0001 ? arcsec.toPrecision(4) : arcsec.toFixed(4)) + '″'
}

function measurements(snapshot: Received, decision: Decision, selected: number) {
  if (!snapshot.lookup) throw Error()
  const data = snapshot.lookup
  const { requests, scope } = data.evaluation
  const base = route(
    { revision: data.revision, report: scope.reportSha256, mode: data.mode },
    data.handle,
  )
  // The saved selector counts every detection, including repeated candids.
  // Resolve the exact page and raw row within its history request.
  const indexes = new Map<string, number>()
  const rows: { candid: string; label: string; href: string }[] = []
  for (const [i, request] of requests.entries())
    for (const page of request.pages)
      for (const d of page.detections) {
        const index = indexes.size
        indexes.set([i, page.number, d.row, d.candid].join('/'), index)
        // The selector includes the entire saved refresh. A decision only
        // links to rows already received at that exact UTC instant.
        if (page.receivedAt.slice(0, -1) <= decision.at.slice(0, -1))
          rows.push({
            candid: d.candid,
            label:
              d.objectId + ' · Request ' + (i + 1) + ' · Page ' + page.number + ' · Row ' + (d.row + 1),
            href: base + '&d=' + index + '&candid=' + d.candid,
          })
      }

  const work = new Map(
    snapshot.reconciliation.work.map((w) => [[w.origin.report, w.origin.claim].join('/'), w]),
  )
  function circle({ report, claim }: Anchor) {
    const item = work.get([report, claim].join('/'))
    const detail = snapshot.cases.reports[report].claims[claim].detail
    if (!item || !item.radiusArcsecDecimal || !detail || !('raDeg' in detail)) throw Error()
    const confidence =
      detail.confidencePercent === null
        ? 'Confidence unknown'
        : detail.confidencePercent + '% confidence'
    const radius = (detail.approximate ? '≈ ' : '') + item.radiusArcsecDecimal + '″'
    const group = el('div', '', 'circle')
    group.append(
      el('small', item.instrument + ' · J2000 · ' + coordinates(item.centreDegDecimal)),
      el('small', 'Radius ' + radius + ' · ' + confidence),
      citation(snapshot, report, claim),
    )
    return group
  }

  function show(o: Observation | LookupRow) {
    const index = indexes.get([o.history, o.page, o.row, o.candid].join('/'))
    if (index === undefined) throw Error()
    const box = el('div', '', 'geometry')
    const row = link('Detection ' + o.candid, base + '&d=' + index + '&candid=' + o.candid)
    box.append(
      row,
      el(
        'small',
        'ZTF / Fink · Request ' + (o.history + 1) + ' · Page ' + o.page + ' · Row ' + (o.row + 1),
      ),
    )
    if (o.conflict) {
      box.append(el('small', 'Conflicting detection versions', 'conflict'))
      const others = rows.filter((r) => r.candid === o.candid && r.href !== row.hash)
      if (others.length) {
        const back = history.state?.caseRoute === location.hash ? history.state.href : undefined
        box.append(
          el('small', 'Other rows with this detection ID'),
          inspect(
            'Other lookup rows',
            others,
            (r) => r.label,
            (r) => link(r.label, r.href),
            Math.max(
              0,
              others.findIndex((r) => r.href === back),
            ),
          ),
        )
      }
    }
    if ('position' in o) {
      box.append(
        el('small', timing[o.timing]),
        el(
          'p',
          distance(o.separationArcsec) + (o.inside ? ' · Centre inside' : ' · Centre outside'),
          'distance',
        ),
        circle(o.position),
      )
      for (const rival of o.rivals)
        box.append(
          el('p', 'Rival centres ' + distance(rival.separationArcsec) + ' apart'),
          el('small', rival.overlap ? 'Circles overlap' : 'Circles are disjoint', 'conflict'),
          circle(rival.position),
        )
    } else box.append(el('small', 'No eligible circle at this decision.'))
    box.append(
      el('small', 'Original cone ' + (o.cone + 1)),
      citation(snapshot, o.queried.report, o.queried.claim, data),
    )
    return box
  }
  const href = location.hash.split('&observation=')[0]
  return inspect<Observation | LookupRow>(
    'Detection comparisons',
    [...decision.observations, ...decision.uncompared],
    (o) =>
      'position' in o
        ? o.candid + ' · ' + (o.inside ? 'Inside' : 'Outside') + ' · ' + distance(o.separationArcsec)
        : o.candid + ' · No comparison',
    show,
    selected,
    (observation) => {
      const depth = history.state?.fromList
      history.pushState(depth ? { fromList: depth + 1 } : null, '', href + '&observation=' + observation)
    },
  )
}

export function explanation(snapshot: Received, index: number, back: string, selected: number) {
  const { assessment } = snapshot
  const decision = assessment.decisions[index]
  const panel = el('section', '', 'explanation')
  panel.id = 'decision'
  panel.setAttribute('aria-label', 'Decision evidence')
  const head = el('div', '', 'decision-top')
  const close = link('Close', back)
  close.id = 'close-decision'
  head.append(el('h2', decision.object), close)
  panel.append(
    head,
    el(
      'small',
      [
        decision.event,
        assessment.current.includes(index) ? 'Current' : 'Historical',
        utc(decision.at),
      ].join(' · '),
    ),
    el('p', states[decision.state] + ' · ' + decision.reason, 'verdict ' + decision.state),
  )
  function sources(title: string, origins: (Anchor | number)[]) {
    if (!origins.length) return
    panel.append(el('h3', title))
    for (const ref of origins)
      panel.append(
        typeof ref === 'number' ? citation(snapshot, ref) : citation(snapshot, ref.report, ref.claim),
      )
  }
  sources('Reported support', decision.support)
  sources('Reported opposition', decision.opposition)
  for (const { report, support } of decision.withdrawals) {
    sources('Withdrawal', [report])
    sources('Removed support', [support])
  }
  if (decision.conflicts.length) {
    panel.append(el('h3', 'Competing editions'))
    const editions = new Set(decision.conflicts)
    for (const passage of decision.conflictPassages) {
      const { report, claim } =
        'claim' in passage ? passage.claim : { report: passage.withdrawal, claim: undefined }
      panel.append(citation(snapshot, report, claim))
      editions.delete(report)
    }
    // An edition that dropped the assertion can still contest its sibling.
    for (const report of editions) panel.append(citation(snapshot, report, null))
  }
  sources('Replacement reports', decision.replacements)
  const contested = new Set(decision.conflicts)
  sources(
    'Trigger times',
    decision.triggers.filter((ref) => !contested.has(ref.report)),
  )
  if (decision.observations.length || decision.uncompared.length)
    panel.append(
      el('h3', decision.observations.length ? 'Central positions' : 'Original lookup evidence'),
      el(
        'small',
        (decision.observations.length ? 'Inside includes the boundary. ' : '') +
          'Optical uncertainty and coverage are unknown.',
      ),
      measurements(snapshot, decision, selected),
    )
  panel.append(el('small', assessment.rule + ' · ' + assessment.interpretation, 'anchor'))
  return panel
}
