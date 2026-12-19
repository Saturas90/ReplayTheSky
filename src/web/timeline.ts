import type { Snapshot } from '../core/view'
import { btn, icon, clock, date, esc, get, hour, minute } from './ui'
import { clamp } from './projection'

export const fraction = (at: number, left: number, span: number) => (at - left) / span
export const instant = (x: number, width: number, left: number, span: number) =>
  left + clamp(x / width, 0, 1) * span
type Seek = (at: number, step?: 'prev' | 'next', active?: () => boolean) => Promise<void>
export class Timeline {
  private track = get('track')
  private start = 0
  private end = 0
  private left = 0
  private span = 0
  private speed = 1
  private latest = 0
  // Only consecutive seeks use the pending target. The ruler paints confirmed data.
  private requested = 0
  private pending?: Promise<void>
  private drag = false
  private tickKey = ''
  private markKey = ''
  private playing = false
  private frame = 0
  private run = 0
  private observer = new ResizeObserver(() => this.ticks())
  constructor(private seek: Seek) {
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
        .join('')
    this.observer.observe(this.track)
    const target = (e: PointerEvent) => {
      const r = this.track.getBoundingClientRect()
      this.jump(Math.round(instant(e.clientX - r.left, r.width, this.left, this.span) / minute) * minute)
    }
    this.track.addEventListener('pointerdown', (e) => {
      if (e.button) return
      this.drag = true
      this.track.setPointerCapture(e.pointerId)
      this.track.focus()
      target(e)
    })
    this.track.addEventListener('pointermove', (e) => {
      if (this.drag) target(e)
    })
    this.track.addEventListener('lostpointercapture', () => {
      this.drag = false
      this.follow(this.latest)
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
        this.jump(dest[e.key])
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
  reset(s: Snapshot) {
    this.pause()
    this.start = this.left = s.start
    this.span = s.windowEnd - s.start
    this.end = s.end
    this.latest = s.at
    this.track.setAttribute('aria-valuemin', String(s.start))
    this.track.setAttribute('aria-valuemax', String(s.end))
    this.setSpeed(1)
  }
  setSpeed(speed: number) {
    const was = this.playing
    this.pause()
    this.speed = speed
    document.querySelector('[data-act="speed"]')!.innerHTML = speed + '× ' + icon('down', 16)
    if (was) this.play()
  }
  jump(at: number, step?: 'prev' | 'next') {
    this.pause()
    this.requested = clamp(at, this.start, this.end)
    this.pending = this.seek(this.requested, step)
  }
  change(step: 'prev' | 'next') {
    this.jump(this.requested, step)
  }
  zoom(factor: number) {
    const f = fraction(this.latest, this.left, this.span)
    this.span = clamp(this.span * factor, 15 * minute, this.end - this.start)
    this.left = clamp(this.latest - this.span * f, this.start, this.end - this.span)
    this.ticks()
    this.paint()
  }
  private follow(at: number) {
    if (at < this.left || at > this.left + this.span) {
      this.left = clamp(at - this.span * 0.68, this.start, this.end - this.span)
    }
  }
  private ticks() {
    const w = this.track.clientWidth
    if (!w || !this.span) return
    const key = [w, this.left, this.span].join(',')
    if (this.tickKey === key) return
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
    this.milestones()
  }
  private marks: Snapshot['milestones'] = []
  private milestones() {
    const w = this.track.clientWidth
    if (!w) return
    const key = JSON.stringify([this.tickKey, this.marks])
    if (key === this.markKey) return
    this.markKey = key
    const occupied = [-200, -200]
    const labels: string[] = []
    for (const [i, m] of this.marks.entries()) {
      const f = fraction(m.at, this.left, this.span)
      if (f < 0 || f > 1) continue
      const width = Math.min(w, Math.ceil(m.label.length * (w > 650 ? 8.5 : 6.7) + 18))
      const x = clamp(w * f - (w < 550 && i === 1 ? 20 : 0), width / 2, w - width / 2)
      const row = occupied.findIndex((end) => x - width / 2 > end + 4)
      if (row >= 0) occupied[row] = x + width / 2
      labels.push(
        `<button class="milestone row${row}" data-jump="${m.at}" style="left:${100 * f}%;--shift:${x - w * f}px;--color:${['#cc9cf8', '#f5d87a', '#7ef9ce', '#8bb7ff'][i % 4]}" aria-label="${esc(m.label)} · ${clock(m.at)} UTC" title="${esc(m.label)} · ${clock(m.at)} UTC">${row >= 0 ? `<span>${esc(m.label)}</span>` : ''}</button>`,
      )
    }
    get('milestones').innerHTML = labels.join('')
  }
  private paint() {
    const f = fraction(this.latest, this.left, this.span)
    this.track.style.setProperty('--cursor', 100 * clamp(f, 0, 1) + '%')
    this.track.setAttribute('aria-valuenow', String(this.latest))
    this.track.setAttribute('aria-valuetext', date(this.latest) + ' ' + clock(this.latest) + ' UTC')
    get('date').textContent = date(this.latest)
    get('clock').textContent = clock(this.latest) + ' UTC'
  }
  update(s: Snapshot) {
    this.pending = undefined
    this.requested = this.latest = s.at
    if (!this.drag) this.follow(s.at)
    this.marks = s.milestones
    this.ticks()
    this.milestones()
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
    }
  }
  toggle() {
    if (this.playing) this.pause()
    else this.play()
  }
  private async play() {
    this.playing = true
    this.playButton(true)
    const run = ++this.run
    if (this.pending) await this.pending
    if (run !== this.run) return
    if (this.latest >= this.end) {
      this.pause()
      get('announcer').textContent = 'End of demo'
      return
    }
    const from = this.latest,
      zero = performance.now()
    const advance = async (now: number) => {
      if (run !== this.run) return
      const at = Math.min(
        this.end,
        from + Math.floor((Math.max(0, now - zero) * this.speed * hour) / 1000 / minute) * minute,
      )
      if (at !== this.latest) await this.seek(at, undefined, () => run === this.run)
      if (run !== this.run) return
      if (at >= this.end) {
        this.pause()
        return
      }
      this.frame = requestAnimationFrame(advance)
    }
    this.frame = requestAnimationFrame(advance)
  }
}
