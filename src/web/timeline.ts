import type { Snapshot, Policy } from '../core/view'
import { btn, icon, clock, date, esc, get, hour, minute, preciseClock } from './ui'
import { clamp } from './projection'

export const fraction = (at: number, left: number, span: number) => (at - left) / span
export const instant = (x: number, width: number, left: number, span: number) =>
  left + clamp(x / width, 0, 1) * span
export interface Move {
  at?: number
  ns?: number
  observed?: number | 'latest'
  observedNs?: number
  policy?: Policy
  step?: 'prev' | 'next'
  active?: () => boolean
  skip?: boolean
  replace?: boolean
}
type Seek = (move: Move) => Promise<void>
export const displayedTime = (s: Snapshot) => s.observed ?? s.at
export const displayedNs = (s: Snapshot) => s.observedNs ?? s.ns
export function validStep(move: Move, data: Snapshot) {
  if (!move.step) return true
  const origin = move.observed ?? move.at
  if (typeof origin !== 'number') return false
  const ns = (move.observed === undefined ? move.ns : move.observedNs) ?? 0
  const delta = displayedTime(data) - origin || displayedNs(data) - ns
  // Equality is a valid response only when already at the requested edge.
  if (move.step === 'prev') return delta < 0 || (delta === 0 && origin === data.start && ns === 0)
  const end = move.observed === undefined ? data.end : data.at
  const endNs = move.observed === undefined ? 0 : data.ns
  return delta > 0 || (delta === 0 && origin === end && ns === endNs)
}

export function interval(previous: Snapshot, next: Snapshot) {
  const rest = displayedNs(next) - displayedNs(previous)
  const ms = displayedTime(next) - displayedTime(previous) - (rest < 0 ? 1 : 0)
  const ns = (ms % 1000) * 1_000_000 + ((rest + 1_000_000) % 1_000_000)
  const hours = Math.trunc(ms / hour)
  const minutes = Math.trunc((ms % hour) / minute)
  const seconds = Math.trunc((ms % minute) / 1000)
  const decimals = ns ? '.' + String(ns).padStart(9, '0').replace(/0+$/, '') : ''
  return (
    [hours && hours + 'h', minutes && minutes + 'm', (seconds || ns) && seconds + decimals + 's']
      .filter(Boolean)
      .join(' ') || '0s'
  )
}
export class Timeline {
  private track = get('track')
  private start = 0
  private end = 0
  private left = 0
  private span = 0
  private initialSpan = 0
  private speed = 1
  private latest = 0
  private latestNs = 0
  private fixedNs = 0
  private precise = false
  private fixedAt?: number
  private changingAxis = false
  // Only consecutive seeks use the pending target. The ruler paints confirmed data.
  private requested = 0
  private requestedNs = 0
  private pending?: Promise<void>
  private drag?: { origin: number; left: number; span: number }
  private tickKey = ''
  private markKey = ''
  private playing = false
  private frame = 0
  private run = 0
  private observer = new ResizeObserver(() => this.ticks())
  constructor(
    private seek: Seek,
    private changed: () => void,
  ) {
    get('buttons').innerHTML =
      btn('play', 'Play', 'play', 28) +
      btn('prev', 'Previous change', 'prev', 20) +
      `<button data-act="speed" title="Playback speed" aria-label="Playback speed" aria-expanded="false" aria-controls="speeds">1× ${icon('down', 16)}</button>` +
      btn('next', 'Next change', 'next', 20)
    get('speeds').innerHTML =
      '<h3>Replay speed</h3>' +
      [0.1, 0.5, 1, 6, 24]
        .map(
          (v) =>
            `<button data-speed="${v}">${v}× <small>${v < 1 ? v * 60 + ' min' : v + ' h'} / second</small></button>`,
        )
        .join('') +
      '<label hidden><input type="checkbox" id="skipGaps">Skip gaps during play</label>'
    this.observer.observe(this.track)
    const target = (e: PointerEvent) => {
      if (!this.drag) return
      const r = this.track.getBoundingClientRect()
      // Refit confirmed rewinds without changing the mapping under a held pointer.
      const { left, span, origin } = this.drag
      this.jump(
        Math.round(instant(e.clientX - r.left, r.width, left, span) / minute) * minute,
        undefined,
        false,
        origin !== this.latest,
      )
    }
    this.track.addEventListener('pointerdown', (e) => {
      if (e.button) return
      this.drag = { origin: this.latest, left: this.left, span: this.span }
      this.track.setPointerCapture(e.pointerId)
      this.track.focus()
      target(e)
    })
    this.track.addEventListener('pointermove', target)
    this.track.addEventListener('lostpointercapture', () => {
      this.drag = undefined
    })
    this.track.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault()
        this.zoom(e.deltaY < 0 ? 0.5 : 2)
      },
      { passive: false },
    )
    this.track.addEventListener('keydown', (e) => {
      const step = e.shiftKey ? hour : minute
      const dest: Record<string, number> = {
        ArrowLeft: this.requested - step,
        ArrowRight: this.requested + step,
        Home: this.start,
        End: this.end,
        ArrowUp: this.requested + step,
        ArrowDown: this.requested - step,
      }
      if (e.key in dest) {
        e.preventDefault()
        this.jump(
          dest[e.key],
          undefined,
          false,
          false,
          e.key === 'Home' ? 0 : e.key === 'End' ? this.fixedNs : this.requestedNs,
        )
      }
      if (e.key === '+' || e.key === '-' || e.key === '=') {
        e.preventDefault()
        this.zoom(e.key === '-' ? 2 : 0.5)
      }
    })
    document.addEventListener('visibilitychange', () => {
      if (document.hidden) this.pause()
    })
  }
  private clearRuler() {
    this.drag = undefined
    this.tickKey = this.markKey = ''
    get('ticks').replaceChildren()
    get('milestones').replaceChildren()
  }
  clear() {
    this.pause()
    this.lockAxis(false)
    this.clearRuler()
    this.span = 0
    this.marks = []
    this.track.style.removeProperty('--cursor')
    for (const key of ['min', 'max', 'now', 'text']) this.track.removeAttribute('aria-value' + key)
    this.track.inert = true
  }
  reset(s: Snapshot) {
    this.pause()
    this.pending = undefined
    this.fixedAt = s.observed === undefined ? undefined : s.at
    this.fixedNs = s.observed === undefined ? 0 : s.ns
    this.precise = s.mode !== 'synthetic'
    this.start = this.left = s.start
    // Keep the first night's changes legible even for a multi-day Rust run.
    this.initialSpan = Math.min(s.windowEnd - s.start, 30 * hour)
    this.end = this.fixedAt ?? s.end
    this.span = this.initialSpan = Math.min(this.initialSpan, Math.max(minute, this.end - this.start))
    this.latest = displayedTime(s)
    this.track.setAttribute('aria-valuemin', String(s.start))
    this.track.setAttribute('aria-valuemax', String(this.end))
    this.track.setAttribute('aria-label', this.fixedAt ? 'Observation time UTC' : 'Replay time UTC')
    get('chronology').hidden = false
    document.querySelector('[data-act="knowledge"]')!.setAttribute('aria-pressed', String(!this.fixedAt))
    document.querySelector('[data-act="exposure"]')!.setAttribute('aria-pressed', String(!!this.fixedAt))
    const fixed = get('fixedCutoff')
    fixed.hidden = !this.fixedAt
    fixed.textContent = this.fixedAt
      ? 'Knowledge fixed at ' +
        date(s.at) +
        ' · ' +
        (this.precise || s.ns || s.at % minute ? preciseClock(s.at, s.ns) : clock(s.at)) +
        ' UTC'
      : ''
    get('skipGaps').parentElement!.hidden = false
    this.setSpeed(1)
    this.track.inert = false
  }
  setSpeed(speed: number) {
    const was = this.playing
    this.pause()
    this.speed = speed
    document.querySelector('[data-act="speed"]')!.innerHTML = speed + '× ' + icon('down', 16)
    if (was) this.play()
  }
  private move(at: number, ns = 0): Move {
    if (at < this.start) ns = 0
    if (at > this.end || (at === this.end && ns > this.fixedNs)) ns = this.fixedNs
    at = clamp(at, this.start, this.end)
    return this.fixedAt === undefined
      ? { at, ns }
      : { at: this.fixedAt, ns: this.fixedNs, observed: at, observedNs: ns }
  }
  jump(at: number, step?: 'prev' | 'next', skip = false, replace = false, ns = 0) {
    this.request({ ...this.move(at, ns), step, skip, replace })
  }
  change(step: 'prev' | 'next', skip = false) {
    this.jump(this.latest, step, skip, false, this.latestNs)
  }
  request(move: Move) {
    if (this.changingAxis || move.at === undefined) return
    this.pause()
    this.requested = typeof move.observed === 'number' ? move.observed : move.at
    this.requestedNs = (typeof move.observed === 'number' ? move.observedNs : move.ns) ?? 0
    this.pending = this.seek(move)
    if (move.policy || (move.observed === undefined) !== (this.fixedAt === undefined))
      this.lockAxis(true)
  }
  // Until the server confirms the new axis, a step on the old ruler could
  // move the knowledge cutoff instead of the exposure cursor.
  private lockAxis(locked: boolean) {
    if (locked === this.changingAxis) return
    this.changingAxis = locked
    this.track.inert = locked
    for (const button of document.querySelectorAll<HTMLButtonElement>(
      '#buttons button, #dateBtn, #delivery, #milestones button, [data-act="skip"]',
    ))
      button.disabled = locked
    const axes = get('chronology').querySelector('[role="group"]')!
    if (locked) axes.setAttribute('aria-disabled', 'true')
    else axes.removeAttribute('aria-disabled')
  }
  zoom(factor: number) {
    if (this.changingAxis || this.end - this.start < 15 * minute) return
    const f = fraction(this.latest, this.left, this.span)
    this.span = clamp(this.span * factor, 15 * minute, this.end - this.start)
    this.left = clamp(this.latest - this.span * f, this.start, this.end - this.span)
    this.ticks()
    this.paint()
    this.changed()
  }
  save(link: URLSearchParams) {
    if (this.span !== this.initialSpan || this.left !== this.start) {
      link.set('left', String(this.left))
      link.set('span', String(this.span))
    }
  }
  restore(link: URLSearchParams) {
    const left = Number(link.get('left')),
      span = Number(link.get('span'))
    if (!(
      left >= this.start &&
      span >= 15 * minute &&
      left + span <= this.end &&
      left <= this.latest &&
      this.latest <= left + span
    ))
      return
    this.left = left
    this.span = span
    this.ticks()
    this.paint()
  }
  private follow(at: number, rewound = false) {
    // Recompute automatic bounds from the confirmed earlier cutoff alone.
    if (this.span === this.initialSpan && at <= this.start + this.span) {
      this.left = this.start
    } else if (rewound || at < this.left || at > this.left + this.span) {
      this.left = clamp(at - this.span * 0.68, this.start, this.end - this.span)
    }
  }
  private ticks() {
    const w = this.track.clientWidth
    // A compact layout can collapse the ruler across several snapshots.
    // Discard both render caches even if the original width will return.
    if (!w || !this.span) return this.clearRuler()
    const key = [w, this.left, this.span].join(',')
    if (this.tickKey === key) return this.milestones(w)
    this.tickKey = key
    const interval =
      ([1, 2, 5, 10, 15, 30, 60, 120, 180, 240, 360, 480, 720, 1440, 2880].find(
        (m) => (w * m * minute) / this.span >= (w < 550 ? 70 : 108),
      ) ?? 2880) * minute
    const minor = interval >= hour ? interval / 6 : interval / 5
    let html = ''
    for (let t = Math.ceil(this.left / minor) * minor; t <= this.left + this.span; t += minor) {
      const f = fraction(t, this.left, this.span)
      const major = t % interval === 0
      html += `<span class="tick ${major ? 'major' : ''}" style="left:${100 * f}%">${major ? `<span style="left:${clamp(f * w, 25, w - 25) - f * w}px">${date(t, false)}<br>${clock(t)}</span>` : ''}</span>`
    }
    get('ticks').innerHTML = html
    this.milestones(w)
  }
  private marks: Snapshot['milestones'] = []
  private milestones(w: number) {
    const key = JSON.stringify([this.tickKey, this.marks])
    if (key === this.markKey) return
    this.markKey = key
    // Lay out labels from the latest receipt backwards. Close measurements and
    // image deliveries can be a few pixels apart. Never move their time markers.
    const available = [w, w]
    const labels: string[] = []
    for (let i = this.marks.length - 1; i >= 0; i--) {
      const m = this.marks[i]
      const f = fraction(m.at, this.left, this.span)
      if (f < 0 || f > 1) continue
      const width = Math.min(w, Math.ceil(m.label.length * (w > 650 ? 8.5 : 6.7) + 18))
      const ideal = clamp(w * f, width / 2, w - width / 2)
      const fits = available.map((end) => Math.min(ideal, end - width / 2))
      const best = fits[0] >= fits[1] ? 0 : 1
      const x = fits[best]
      const row = x < width / 2 || ideal - x > width ? -1 : best
      if (row >= 0) available[row] = x - width / 2 - 4
      const stamp = this.precise || m.ns ? preciseClock(m.at, m.ns) : clock(m.at)
      labels.unshift(
        `<button class="milestone row${row}" data-jump="${m.at}" data-ns="${m.ns ?? 0}" style="left:${100 * f}%;--shift:${x - w * f}px;--color:${['#cc9cf8', '#f5d87a', '#7ef9ce', '#8bb7ff'][i % 4]}" aria-label="${esc(m.label)} · ${stamp} UTC" title="${esc(m.label)} · ${stamp} UTC">${row >= 0 ? `<span>${esc(m.label)}</span>` : ''}</button>`,
      )
    }
    get('milestones').innerHTML = labels.join('')
    if (this.changingAxis)
      for (const button of get('milestones').querySelectorAll('button')) button.disabled = true
  }
  private paint() {
    const f = fraction(this.latest, this.left, this.span)
    this.track.style.setProperty('--cursor', 100 * clamp(f, 0, 1) + '%')
    this.track.setAttribute('aria-valuenow', String(this.latest))
    const stamp = preciseClock(this.latest, this.latestNs)
    this.track.setAttribute('aria-valuetext', date(this.latest) + ' ' + stamp + ' UTC')
    get('date').textContent = date(this.latest)
    const precise = this.precise || this.latestNs !== 0 || this.latest % 1000 !== 0
    get('clock').textContent = (precise ? stamp : clock(this.latest, !!this.fixedAt)) + ' UTC'
    get('clock').classList.toggle('precise', precise)
  }
  update(s: Snapshot) {
    this.lockAxis(false)
    this.pending = undefined
    const rewound =
      displayedTime(s) < this.latest ||
      (displayedTime(s) === this.latest && displayedNs(s) < this.latestNs)
    this.requested = this.latest = displayedTime(s)
    this.requestedNs = this.latestNs = displayedNs(s)
    if (rewound) this.span = this.initialSpan
    this.follow(this.latest, rewound)
    this.marks = s.milestones
    this.ticks()
    this.paint()
  }
  private playButton(playing: boolean) {
    const b = document.querySelector('[data-act="play"]')!
    const label = playing ? 'Pause' : 'Play'
    b.setAttribute('aria-label', label)
    b.setAttribute('title', label)
    b.innerHTML = icon(playing ? 'pause' : 'play', 28)
  }
  pause() {
    cancelAnimationFrame(this.frame)
    this.run++
    if (this.playing) {
      this.playing = false
      this.playButton(false)
      this.changed()
    }
  }
  toggle() {
    if (this.changingAxis) return
    if (this.playing) this.pause()
    else this.play()
  }
  private atEnd() {
    return this.latest === this.end && (this.fixedAt === undefined || this.latestNs === this.fixedNs)
  }
  private async play() {
    this.playing = true
    this.playButton(true)
    const run = ++this.run
    if (this.pending) await this.pending
    if (run !== this.run) return
    if (this.atEnd()) {
      this.pause()
      get('announcer').textContent = 'End of demo'
      return
    }
    const from = this.latest,
      fromNs = this.latestNs,
      zero = performance.now()
    let skippedAt = zero
    const advance = async (now: number) => {
      if (run !== this.run) return
      const skip = get<HTMLInputElement>('skipGaps').checked
      const at =
        from + Math.floor((Math.max(0, now - zero) * this.speed * hour) / 1000 / minute) * minute
      if (skip ? now - skippedAt >= 1000 : at !== this.latest) {
        await this.seek({
          ...this.move(skip ? this.latest : at, skip ? this.latestNs : fromNs),
          step: skip ? 'next' : undefined,
          skip,
          replace: this.latest !== from || this.latestNs !== fromNs,
          active: () => run === this.run,
        })
        skippedAt = performance.now()
      }
      if (run !== this.run) return
      if (this.atEnd()) {
        this.pause()
        return
      }
      this.frame = requestAnimationFrame(advance)
    }
    this.frame = requestAnimationFrame(advance)
  }
}
