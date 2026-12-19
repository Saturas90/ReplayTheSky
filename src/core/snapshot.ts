import { separation } from './angles'
import type { Observation, Position, Report, Sample, Snapshot, Stamp } from './view'

type Mention = Pick<Observation, 'objectId' | 'observedAt' | 'band'>
type TimedReport = Omit<Report, 'mention'> & { mention?: Mention }
interface Measurement {
  label: string
  availableAt: number
  observation: Omit<Observation, 'availableAt' | 'separation' | 'inside' | 'cutouts'>
  cutouts: (Stamp & { availableAt: number })[]
}

export interface Replay {
  initial: { windowStart: number; windowEnd: number; cursor: number; horizontalFovDeg: number }
  event: { knownFrom: number; name: string; mission: string; type: string }
  markers: Sample[]
  reports: TimedReport[]
  measurements: Measurement[]
}

function resolveMention(mention: Mention, detections: Observation[]) {
  const { objectId, observedAt, band } = mention
  const matches = detections.filter(
    (d) =>
      d.objectId === objectId &&
      d.band === band &&
      d.observedAt >= observedAt - 500 &&
      d.observedAt < observedAt + 500,
  )
  return { objectId, candid: matches.length === 1 ? matches[0].candid : null }
}

function preferredPosition(reports: TimedReport[]) {
  // Within this normalized demo a later report from the same instrument is a refinement.
  const latest = new Map<string, Position>()
  for (const report of reports) {
    for (const p of report.positions) latest.set(p.instrument, p)
  }
  return [...latest.values()].sort((a, b) => a.radiusArcsec - b.radiusArcsec)[0] ?? null
}

function visibleStamp(
  { kind, src, sourceUrl, availableAt }: Measurement['cutouts'][number],
  at: number,
): Stamp {
  return availableAt <= at ? { kind, src, sourceUrl } : { kind, src: null, sourceUrl: '' }
}

const hour = 3_600_000
export function snapshot(replay: Replay, at = replay.initial.cursor, step?: 'prev' | 'next'): Snapshot {
  const { windowStart: start, windowEnd, horizontalFovDeg: fov, cursor } = replay.initial
  // The range is part of the demo clock. Never derive it from a future delivery.
  const end = (Math.floor(cursor / hour) + 4 * 24) * hour
  const { knownFrom, name, mission, type } = replay.event
  const entries = [...replay.reports, ...replay.measurements]
  at = Math.min(end, Math.max(start, at))
  if (step) {
    const times = [
      knownFrom,
      ...entries.map((e) => e.availableAt),
      ...replay.measurements.flatMap((d) =>
        d.cutouts.map((c) => Math.max(c.availableAt, d.availableAt)),
      ),
    ]
    const visibleChanges = times.filter((t) => t >= knownFrom && t >= start && t <= end)
    at =
      step === 'prev'
        ? Math.max(start, ...visibleChanges.filter((t) => t < at))
        : Math.min(end, ...visibleChanges.filter((t) => t > at))
  }
  const view: Snapshot = {
    at,
    start,
    windowEnd,
    end,
    fov,
    markers: replay.markers,
    events: [],
    milestones: [],
  }
  if (knownFrom > at) return view
  const due = (e: { availableAt: number }) => e.availableAt <= at
  const history = replay.reports.filter(due)
  const position = preferredPosition(history)
  const detections = replay.measurements.filter(due).map(({ cutouts, availableAt, observation }) => {
    const distance = position ? separation(position, observation) : null
    return {
      ...observation,
      availableAt,
      separation: distance,
      inside: position && distance !== null ? distance <= position.radiusArcsec : null,
      cutouts: cutouts.map((c) => visibleStamp(c, at)),
    }
  })
  const reports = history.map(({ mention, ...report }) =>
    mention ? { ...report, mention: resolveMention(mention, detections) } : report,
  )
  view.events.push({ name, mission, type, position, reports, detections })
  view.milestones = entries
    .filter(due)
    .sort((a, b) => a.availableAt - b.availableAt)
    .map((e) => ({ label: e.label, at: e.availableAt }))
  return view
}
