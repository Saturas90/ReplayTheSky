import type { Snapshot } from '../core/view'

// Old overview links predate the explicit clock, axis and revision fields.
const policy = { mode: 'synthetic', clock: 'received' }
export function readLink() {
  if (location.hash.startsWith('#sky?')) return new URLSearchParams(location.hash.slice(5))
}

export function compatible(link: URLSearchParams, s: Snapshot) {
  // IRSA links have always identified a single process-local revision.
  if (s.source === 'rust-irsa' && link.getAll('revision').length !== 1) return false
  if (s.source !== link.get('set') || (link.has('revision') && link.get('revision') !== s.revision))
    return false
  for (const [k, v] of Object.entries(policy)) if (link.has(k) && link.get(k) !== v) return false
  const axis = link.get('axis') ?? 'knowledge'
  const at = Number(link.get('at'))
  return (
    /^\d{13}$/.test(link.get('at') ?? '') &&
    at >= s.start &&
    at <= s.end &&
    (axis === 'knowledge'
      ? !link.has('observed')
      : axis === 'observation' && /^\d{13}$/.test(link.get('observed') ?? ''))
  )
}

export function linkFor(s: Snapshot) {
  const link = new URLSearchParams({
    set: s.source,
    revision: s.revision,
    at: String(s.at),
    ...policy,
    axis: s.observed === undefined ? 'knowledge' : 'observation',
  })
  if (s.observed !== undefined) link.set('observed', String(s.observed))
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
