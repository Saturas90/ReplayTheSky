import type { Received } from './workspace'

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

export function reportRoute(revision: string, sha256: string, anchor?: string | number) {
  const href = '#revision=' + revision + '&report=' + sha256
  return anchor === undefined ? href : href + '&source=' + anchor
}

export function routeTo(snapshot: Received, index: number, anchor?: string | number) {
  return reportRoute(snapshot.revision, snapshot.cases.reports[index].sha256, anchor)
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
