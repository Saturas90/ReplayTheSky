import type { Received } from './workspace'
import type { Display } from './workspace-filter'

export const request = { mode: 'same-origin', cache: 'no-store', redirect: 'error' } as const
export const decimal = /^[0-9]{1,128}$/

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, text = '', className = '') {
  const node = document.createElement(tag)
  if (className) node.className = className
  if (text) node.textContent = text
  return node
}

export function link(name: string, href: string, style = '') {
  const a = el('a', name, style)
  a.href = href
  return a
}

export function options({ query, hideMap }: Display) {
  return (query.size ? '&' + query.toString() : '') + (hideMap ? '&map=off' : '')
}

export function selectEvent(hash: string, fromList = 1) {
  if (location.hash === hash) return
  location.hash = hash
  history.replaceState({ fromList }, '')
}

export function changeView(hash: string, control: string) {
  if (hash === location.hash) return
  history.replaceState({ caseRoute: location.hash, control, fromList: history.state?.fromList }, '')
  if (control === 'position' && history.state?.fromList) selectEvent(hash, history.state.fromList + 1)
  else location.hash = hash
}

export function restoreControl(control: string, field: HTMLElement) {
  if (history.state?.caseRoute === location.hash && history.state.control === control)
    field.id = 'return'
}

export function reportRoute(
  revision: string,
  sha256: string,
  anchor?: string | number,
  display?: Display,
) {
  const pin = display?.pin ? '&lookup=' + display.pin : ''
  const href = '#revision=' + revision + pin + (display ? options(display) : '') + '&report=' + sha256
  return anchor === undefined ? href : href + '&source=' + anchor
}

export function reportId(report: Received['cases']['reports'][number]) {
  return report.sha256 ?? report.payloadSha256
}

export function routeTo(snapshot: Received, index: number, anchor?: string | number) {
  return reportRoute(
    snapshot.revision,
    reportId(snapshot.cases.reports[index]),
    anchor,
    snapshot.display,
  )
}

export function utc(value: string | null) {
  return value ? value.replace('T', ' ').replace(/Z$/, ' UTC') : 'Unknown'
}

export function fold(title: string, ...content: HTMLElement[]) {
  const section = el('details')
  section.append(el('summary', title), ...content)
  return section
}

export function coordinates([ra, dec]: [string, string]) {
  return `RA ${ra}° · Dec ${dec}°`
}
