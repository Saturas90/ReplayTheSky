import type { Snapshot, Policy } from '../core/view'
import type { Move } from './timeline'

export const policies = [
  {
    mode: 'synthetic',
    clock: 'received',
    label: 'Synthetic delivery',
    note: 'Schedule only. Delivery times are simulated.',
  },
  {
    mode: 'strict',
    clock: 'public',
    label: 'Strict public',
    note: 'Publication notices only. Exact report versions and measurement release times are unknown.',
  },
  {
    mode: 'strict',
    clock: 'received',
    label: 'Strict received',
    note: 'No verified local captures of these reports or measurements in this period.',
  },
  {
    mode: 'reconstruction',
    clock: 'public',
    label: 'Archive reconstruction',
    note: 'Inferred from publication dates and assumed UTC exposures. Present-day selection bias and gaps apply. No discovery priority can be inferred.',
  },
] as const

export function policyFor(mode: unknown, clock: unknown) {
  return policies.find((p) => p.mode === mode && p.clock === clock)
}

export function readLink() {
  if (location.hash.startsWith('#sky?')) return new URLSearchParams(location.hash.slice(5))
}

const validNs = (raw: string | null) => raw === null || /^[0-9]{1,6}$/.test(raw)

export function linkPolicy(link: URLSearchParams, s: Snapshot) {
  const keys = ['set', 'revision', 'mode', 'clock', 'axis', 'at', 'ns', 'observed', 'observedNs']
  if (keys.some((k) => link.getAll(k).length > 1) || link.get('set') !== s.source) return
  // Only original overview links predate the clock, axis and revision.
  const legacy =
    s.source !== 'rust-irsa' &&
    ['revision', 'mode', 'clock', 'axis', 'ns', 'observed', 'observedNs'].every((k) => !link.has(k))
  if (!legacy && link.get('revision') !== s.revision) return
  const at = Number(link.get('at')),
    ns = Number(link.get('ns'))
  if (
    !/^\d{13}$/.test(link.get('at') ?? '') ||
    !validNs(link.get('ns')) ||
    at < s.start ||
    at > s.end ||
    (at === s.end && ns)
  )
    return
  if (legacy) return policies[0]
  if (link.get('axis') === 'knowledge') {
    if (link.has('observed') || link.has('observedNs')) return
  } else {
    const observed = Number(link.get('observed'))
    if (
      link.get('axis') !== 'observation' ||
      !/^\d{13}$/.test(link.get('observed') ?? '') ||
      !validNs(link.get('observedNs')) ||
      observed < s.start ||
      observed > at ||
      (observed === at && Number(link.get('observedNs')) > ns)
    )
      return
  }
  return policyFor(link.get('mode'), link.get('clock'))
}

export function requestFor(s: Snapshot, move: Move, policy: Policy) {
  const args = new URLSearchParams({ at: String(move.at) })
  if (move.observed !== undefined) args.set('observed', String(move.observed))
  if (move.step) args.set('step', move.step)
  if (move.ns) args.set('ns', String(move.ns))
  if (move.observedNs) args.set('observedNs', String(move.observedNs))
  args.set('set', s.source)
  args.set('revision', s.revision)
  args.set('mode', policy.mode)
  args.set('clock', policy.clock)
  args.set('axis', move.observed === undefined ? 'knowledge' : 'observation')
  return '?' + args
}

export function linkFor(s: Snapshot) {
  const link = new URLSearchParams({
    set: s.source,
    revision: s.revision,
    at: String(s.at),
    mode: s.mode,
    clock: s.clock,
    axis: s.axis,
  })
  if (s.ns) link.set('ns', String(s.ns))
  if (s.observed !== undefined) link.set('observed', String(s.observed))
  if (s.observedNs) link.set('observedNs', String(s.observedNs))
  return link
}

// History state stores only a focus token. The refetched, eligible DOM owns
// the focus target. Resolve duplicates (e.g. the same row on map and list)
// within the panel that initiated the navigation.
const controls = 'button,[tabindex],input,select,summary'
const regions = '#catalog,#details,#modal,#atlas,#points,#transport,#chronology,#timeline,nav'
function focusKey(node: Element) {
  return JSON.stringify([
    node.closest(regions)?.id,
    node.closest('dt,.sources,.tabs,.strip')?.tagName,
    node.tagName,
    node.id,
    node.hasAttribute('data-act') ? null : node.getAttribute('aria-label'),
    (node as HTMLElement).dataset,
  ])
}
export function focusToken(target: Element | null = document.activeElement) {
  const control = target?.closest(controls)
  return control ? focusKey(control) : undefined
}
export function focusControl(token: unknown) {
  if (typeof token !== 'string') return false
  const element = [...document.querySelectorAll<HTMLElement>(controls)].find(
    (el) => focusKey(el) === token && el.getClientRects().length && !el.closest('[inert]'),
  )
  if (!element) return false
  element.focus()
  return document.activeElement === element
}
