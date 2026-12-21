const paths = {
  search: 'M17 17l5 5 M19 10.5a8.5 8.5 0 1 1-17 0 8.5 8.5 0 0 1 17 0',
  settings:
    'M9 4l1-2h4l1 2 2 1 2-.5 2 3-1 2 1 2 2 1-1 4-2 .5-2 2v2l-4 1.5-1.5-1.5h-2L9 22l-4-1.5v-2l-2-2-2-.5-1-4 2-1 1-2-1-2 2-3 2 .5Z M15.7 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0',
  close: 'M4 4l16 16M20 4 4 20',
  plus: 'M4 12h16M12 4v16',
  minus: 'M4 12h16',
  layers: 'M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5',
  target: 'M20 12a8 8 0 1 1-16 0 8 8 0 0 1 16 0M12 1v6m0 10v6M1 12h6m10 0h6',
  bookmark: 'M6 3h12v18l-6-4-6 4Z',
  expand: 'M9 4H4v5m11-5h5v5M4 15v5h5m6 0h5v-5',
  back: 'M20 12H4m7-7-7 7 7 7',
  play: 'M6 3l15 9-15 9Z',
  pause: 'M6 4h4v16H6zM14 4h4v16h-4z',
  prev: 'M4 5h2v14H4zm15 0L8 12l11 7z',
  next: 'M18 5h2v14h-2zM5 5l11 7-11 7z',
  down: 'M5 9l7 7 7-7',
  up: 'M5 15l7-7 7 7',
  external: 'M6 18 18 6M6 6h12v12',
  info: 'M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M12 11v6M12 7v.5',
  reset: 'M4 9a9 9 0 1 1 0 7M4 3v6h6',
  more: 'M4 12h.2M12 12h.2M20 12h.2',
}
export type Icon = keyof typeof paths
export function icon(name: Icon, size = 22) {
  const solid = ['prev', 'next', 'play', 'pause'].includes(name)
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="${solid ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="${solid ? 0.6 : 1.6}" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[name]}"/></svg>`
}
export function esc(s: string) {
  return s
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
}
export const get = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T
export const btn = (action: string, label: string, i: Icon, size = 22) =>
  `<button type="button" class="icon" data-act="${action}" title="${label}" aria-label="${label}">${icon(i, size)}</button>`
export const minute = 60000,
  hour = 60 * minute
export const date = (at: number, year = true) =>
  new Date(at).toLocaleDateString('en-GB', {
    day: 'numeric',
    month: 'short',
    year: year ? 'numeric' : undefined,
    timeZone: 'UTC',
  })
export const clock = (at: number, seconds = false) =>
  new Date(at).toISOString().slice(11, seconds ? 19 : 16)
export const preciseClock = (at: number, ns = 0) =>
  new Date(at).toISOString().slice(11, 23) + (ns ? String(ns).padStart(6, '0') : '')
export const stampTime = (time: number, ns = 0) =>
  date(time) + ' · ' + (time % 1000 || ns ? preciseClock(time, ns) : clock(time, true)) + ' UTC'
export const external = (url: string, label: string) =>
  url
    ? `<a href="${esc(url)}" target="_blank" rel="noopener noreferrer">${esc(label)} ${icon('external', 16)}</a>`
    : esc(label)
export function storage(key: string, value?: string) {
  try {
    if (value !== undefined) localStorage.setItem('sky.' + key, value)
    return localStorage.getItem('sky.' + key)
  } catch {
    return null
  }
}
