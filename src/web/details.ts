import { arcsecond } from '../core/angles'
import type { CaseView, IrsaProvenance, Observation, Position, Sample, Stamp } from '../core/view'
import { btn, esc, icon, clock, date, external, stampTime, preciseClock } from './ui'
import { plane } from './projection'
import { localFov } from './map'

const kindName = (kind: Stamp['kind']) => (kind === 'Template' ? 'Reference' : kind)
const archiveWarning =
  '<small class="archiveNote">External archives may include later edits or observations.</small>'
const assessment = {
  supported: 'Supported by a report',
  proposed: 'Proposed by position and timing',
} satisfies Record<Observation['assessment'], string>
function field(p: Position, d?: Observation) {
  const w = 420,
    h = 204
  const projection = plane({ ...p, fov: localFov(p, w, h) }, w, h)
  const v = d && projection.project(d)
  const r = projection.scale * Math.tan(p.radiusArcsec * arcsecond)
  const unit = p.radiusArcsec / 2
  const width = projection.scale * Math.tan(unit * arcsecond)
  const candidate =
    v && Math.abs(v.x - w / 2) < w / 2 && Math.abs(v.y - h / 2) < h / 2
      ? `<g transform="translate(${v.x},${v.y})" stroke="#7ef9ce" stroke-width="1.7"><path d="M-13 0h9m8 0h9M0 -13v9m0 8v9"/><circle r="2" fill="#d3fff8"/></g>`
      : ''
  return `<button class="field" data-act="field" aria-label="Zoom to field" title="Zoom to field">
 <svg viewBox="0 0 ${w} ${h}" aria-hidden="true">
 <circle cx="210" cy="102" r="${r}" fill="#b68efa0a" stroke="#d3a6ff" stroke-width="1.65" stroke-dasharray="6 5"/>
 <circle cx="210" cy="102" r="2.8" fill="#f3f5ff"/>
 ${candidate}
 <g stroke="#cdd5e9" stroke-width="1.4"><path d="M394 174v9m0-4.5h-${width}m0-4.5v9"/></g>
 <text x="${394 - width / 2}" y="169" fill="#f5f7fc" text-anchor="middle" font-size="14">${Number(unit.toPrecision(3))}″</text>
 </svg><span>Position comparison</span>${icon('expand', 18)}</button>`
}
function strip(obs: Observation) {
  return `<div class="strip">${obs.cutouts
    .map(
      (im, i) => `<button data-image="${i}" aria-label="Open ${kindName(im.kind)}">
 <span class="thumb">${image(im)}</span>${kindName(im.kind)}</button>`,
    )
    .join('')}</div>`
}
function image(im: Stamp) {
  return im.src?.startsWith('data:image/png;base64,')
    ? `<img src="${esc(im.src)}" alt="${kindName(im.kind)} cutout">`
    : '<span class="missing">Image unavailable</span>'
}
function provenance(p: IrsaProvenance) {
  const hashes = [
    ['Archive', p.archiveSha256],
    ['Avro packet', p.memberSha256],
    ['Compressed FITS', p.product.gzipSha256],
    ['FITS', p.product.fitsSha256],
    ['Native pixels', p.product.pixelsSha256],
    ['Invalid mask', p.product.invalidMask],
    ['Rendered PNG', p.preview.sha256],
  ]
  return `<p>Retrieved from IRSA ${stampTime(Date.parse(p.fetchedAt))}<br>
 Reference range JD ${p.jdstartref} – ${p.jdendref}</p>
 <p>Independent stretch · ${p.preview.low} to ${p.preview.high} DN. Compare magnitudes on the light curve.</p>
 <details><summary>Packet and pixel evidence</summary>
 <p>Programme ${p.programid} · Filter ${p.fid} · Processing ID ${esc(p.pid)}<br>
 Packet exposure JD ${esc(p.packetJd)}<br>Measurement JD ${esc(p.measurementJd)} · UTC assumed</p>
 <p>Archive member<br><code>${esc(p.member)}</code></p>
 <p>Cutout<br><code>${esc(p.product.file)}</code><br>${esc(p.native)} · ${p.product.invalid} invalid pixels</p>
 <p>${esc(p.render)}<br>${esc(p.stretch)}</p>
 <h3>SHA-256</h3>
 ${hashes.map(([label, digest]) => `<p>${label}<br><code>${esc(digest)}</code></p>`).join('')}
 </details>`
}
function measurement(d: Observation) {
  const exposure = stampTime(d.observedAt, d.observedNs)
  return d.availableAt === null
    ? `Exposure · ${exposure} (assumed)<br>Historical availability unknown`
    : `Observed at ${exposure}<br>Measurement received ${stampTime(d.availableAt)}`
}
export function comparison(d: Observation, i: number) {
  const im = d.cutouts[i]
  const receipt =
    im.receivedAt != null
      ? (im.provenance ? 'Simulated delivery ' : 'Image received ') + stampTime(im.receivedAt)
      : ''
  return `<div class="tabs">${d.cutouts.map((s, n) => `<button aria-pressed="${n === i}" data-image="${n}">${kindName(s.kind)}</button>`).join('')}</div>
 <div class="enlarged">${image(im)}</div>
 <p class="imageReceipt">${esc(im.note)} ${receipt}</p>
 <p>${esc(d.objectId)} · ${esc(d.band)} band<br>Detection <code>${esc(d.candid)}</code></p>
 <p>${measurement(d)}</p>
 ${d.availableAt === null ? '<p>Archive inference · Present-day selection bias and gaps apply.</p>' : ''}
 <p>${im.kind === 'Template' ? 'The reference may combine several epochs. ' : ''}Preview brightness scales may differ.</p>
 ${im.provenance ? provenance(im.provenance) : ''}
 ${external(im.sourceUrl, im.provider ?? 'ZTF via Fink')}${archiveWarning}`
}
function origin(e: CaseView, obs?: Observation) {
  return esc(e.mission) + (obs?.cutouts.some((im) => im.provenance) ? ' · IRSA cutouts' : '')
}
export function details(
  e: CaseView | undefined,
  sample: Sample | undefined,
  obs: Observation | undefined,
  saved: boolean,
  expanded: boolean,
) {
  if (!e && !sample) return ''
  const name = esc(sample?.id ?? e!.name)
  const sub = sample ? 'Simulated marker' : origin(e!, obs) + ' <em>·</em> ' + esc(e!.type)
  const toolbar = `<div class="detailsHead"><h2>Event details</h2>${!sample ? btn('bookmark', saved ? 'Remove bookmark' : 'Save event', 'bookmark', 21) : ''}${btn('close', 'Close details', 'close', 25)}</div>`
  const mobile = `<button data-act="sheet" class="summary" aria-expanded="${expanded}"><b>${name}</b><span>${sample ? 'Simulated marker' : obs?.inside ? 'Optical candidate' : esc(e!.type)}</span>${icon(expanded ? 'down' : 'up')}</button>`
  const intro = `${mobile}<div class="sheetInside">${toolbar}<h1>${name}</h1><p class="origin">${sub}</p>`
  if (sample)
    return (
      intro +
      `<div class="empty">${sample.type} · RA ${sample.raDeg}° · Dec ${sample.decDeg}°<p>This fictional point is for testing the map. It carries no observational evidence.</p><button class="link" data-act="events">Browse events</button></div></div>`
    )
  const p = e!.position
  const point = e!.point
  const source = p ?? point
  const mention = e!.reports.find((r) => r.mention?.candid === obs?.candid && r.mention)
  const status = obs
    ? obs.inside
      ? 'Optical candidate'
      : obs.inside === false
        ? 'Outside region'
        : 'Optical observation'
    : p
      ? 'X-ray localization'
      : point
        ? 'Reported position'
        : 'Case details'
  return (
    intro +
    `${p ? field(p, obs) : `<p class="empty">${esc(point ? point.frame + ' | RA ' + point.raDeg + '° | Dec ' + point.decDeg + '° | Error radius unknown' + (point.availableAt === null ? ' · Inferred' : ' | Received ' + stampTime(point.availableAt)) : (e!.unmappedReason ?? (e!.directions.length ? 'Select a reported position on the whole sky' : 'No position available')))}</p>${point ? '<button data-act="field">Zoom to field</button>' : ''}`}
 <div class="candidate"><i></i><b>${status}</b> <span>${esc(obs?.objectId ?? p?.instrument ?? point?.instrument ?? '')}</span></div>
 ${obs ? `<p class="assessment">${assessment[obs.assessment]} · Association open</p>` : ''}
 <dl>
 ${obs ? `<div><dt>Separation</dt><dd>${obs.separation === null ? 'Unknown' : obs.separation.toFixed(2) + '″'}</dd></div>` : p ? `<div><dt>Right ascension</dt><dd>${p.raDeg.toFixed(4)}°</dd></div><div><dt>Declination</dt><dd>${p.decDeg > 0 ? '+' : ''}${p.decDeg.toFixed(4)}°</dd></div>` : ''}
 ${p ? `<div><dt><button data-act="evidence" title="${p.confidence * 100}% localization confidence">Error radius ${icon('info', 14)}</button></dt><dd>${p.radiusArcsec}″</dd></div>` : ''}
 ${obs ? `<div><dt>Magnitude</dt><dd>${obs.mag.toFixed(2)} ${esc(obs.band)}</dd></div>` : ''}
 </dl>
 ${obs ? strip(obs) : `<p class="empty">${e!.detections.length ? 'Optical observations are available for the preferred position. No comparison for this position.' : 'No optical observation available at this time.'}</p>`}
 <div class="sources">${source ? external(source.url, 'GCN ' + source.circularId) : ''}${obs ? external(obs.url, 'ZTF / Fink') : ''}<button data-act="evidence">Evidence ${icon('expand', 15)}</button></div>
 ${source || obs ? archiveWarning : ''}
 ${mention ? `<p class="follow">${external(mention.url, 'GCN ' + mention.circularId)} describes this candidate. The association remains open.</p>` : ''}</div>`
  )
}
function curve(rows: Observation[], selected: Observation) {
  const minT = Math.min(...rows.map((d) => d.observedAt)),
    maxT = Math.max(...rows.map((d) => d.observedAt))
  const low = Math.min(...rows.map((d) => d.mag - d.magError)) - 0.1,
    high = Math.max(...rows.map((d) => d.mag + d.magError)) + 0.1
  const y = (m: number) => 25 + ((m - low) / (high - low)) * 98
  const choice = (d: Observation) => `${date(d.observedAt, false)} · ${d.mag.toFixed(2)} ${esc(d.band)}`
  const labels = rows.map(choice)
  const identifier = (d: Observation, i: number) =>
    labels.indexOf(labels[i]) !== labels.lastIndexOf(labels[i]) ? ' · ' + esc(d.candid) : ''
  return `<h3>Light curve</h3><div class="plot">
 <svg viewBox="0 0 430 170" role="group" aria-label="Magnitude by observation time">
 <text x="5" y="12">mag</text>
 ${[low, (high + low) / 2, high].map((m) => `<path d="M47 ${y(m)}H417" stroke="#35435b"/><text x="5" y="${y(m) + 4}">${m.toFixed(2)}</text>`).join('')}
 ${(minT === maxT ? [minT] : [minT, maxT]).map((t, i) => `<text x="${minT === maxT ? 230 : i ? 376 : 86}" y="144" text-anchor="middle">${date(t, false)} ${clock(t)}</text>`).join('')}
 <text x="230" y="166" text-anchor="middle">Observed at · UTC</text>
 ${rows
   .map((d, i) => {
     const x = minT === maxT ? 230 : 86 + ((d.observedAt - minT) / (maxT - minT)) * 290
     const color = d.band === 'g' ? '#80f4d0' : d.band === 'r' ? '#f4d878' : '#c69af7'
     const glyph =
       d.band === 'g'
         ? `<circle cx="${x}" cy="${y(d.mag)}" r="6" fill="${color}"/>`
         : `<rect x="${x - 5}" y="${y(d.mag) - 5}" width="10" height="10" fill="${color}" transform="rotate(${d.band === 'r' ? 45 : 0} ${x} ${y(d.mag)})"/>`
     // 60 viewBox units give at least 44 CSS px on both supported layouts.
     return `<g data-point="${esc(d.candid)}" tabindex="0" role="button" aria-label="${date(d.observedAt, false)} ${preciseClock(d.observedAt, d.observedNs)} · ${d.mag} ${esc(d.band)}${identifier(d, i)}" stroke="${color}">
 <rect x="${x - 30}" y="${y(d.mag) - 30}" width="60" height="60" fill="transparent" stroke="none"/>
 <path stroke-width="2" d="M${x} ${y(d.mag - d.magError)}v${y(d.mag + d.magError) - y(d.mag - d.magError)}m-6 0h12M${x - 6} ${y(d.mag - d.magError)}h12"/>
 ${glyph}
 <circle cx="${x}" cy="${y(d.mag)}" r="13" fill="transparent" stroke-width="${d === selected ? 1.5 : 0}"/></g>`
   })
   .join('')}</svg></div>
 <div class="choices">${rows.map((d, i) => `<button data-point="${esc(d.candid)}" aria-pressed="${selected === d}"><span>${labels[i]}${identifier(d, i)}</span></button>`).join('')}</div>`
}
export function evidence(e: CaseView, o?: Observation) {
  const p = e.position
  return `<p>${origin(e, o)} · ${esc(e.type)}</p>
 ${p ? `<p>${esc(p.instrument)} reports a ${p.radiusArcsec}″ radius at ${Math.round(p.confidence * 100)}% confidence. This confidence describes the position uncertainty. The chance of a shared origin is unknown.</p>` : ''}
 ${
   o
     ? `<p>${esc(o.objectId)} ${o.inside === null ? 'has no comparable position' : `is ${o.separation!.toFixed(4)}″ from the centre, ${o.inside ? 'inside' : 'outside'} the reported circle`}. Its position error is unknown. ${assessment[o.assessment]}. A physical association remains open.</p>
 ${curve(e.detections, o)}
 <p>${o.mag} ± ${o.magError} mag · ${esc(o.band)} band<br>${measurement(o)}<br>RA ${o.raDeg}° · Dec ${o.decDeg}°<br>Detection <code>${esc(o.candid)}</code> · ${external(o.url, 'ZTF / Fink')}${archiveWarning}</p>${strip(o)}`
     : ''
 }
 <h3>Report history</h3>
 ${archiveWarning}
 ${e.reports
   .map(
     (r) => `<article>${external(r.url, 'GCN ' + r.circularId)} · ${esc(r.label)}
 <p>Published ${date(r.publishedAt)} · ${preciseClock(r.publishedAt)} UTC<br>${r.availableAt === null ? 'Archived text inferred at publication. Original version unknown.' : 'Available in demo ' + stampTime(r.availableAt)}</p>
 ${r.positions.map((p) => `<p>${esc(p.instrument)} · ${esc(p.frame)} · ${p.radiusArcsec}″<br>RA ${p.raDeg.toFixed(4)}° · Dec ${p.decDeg.toFixed(4)}°</p>`).join('')}
 ${r.points.map((p) => `<p>${esc(p.instrument)} · ${esc(p.frame)} · Error radius unknown<br>RA ${p.raDeg}° · Dec ${p.decDeg}°</p>`).join('')}
 ${r.mention ? `<p>The team proposed ${esc(r.mention.objectId)} as a candidate. ${r.mention.candid ? 'Matching detection ' + r.mention.candid : 'No unique detection.'}</p>` : ''}
 <button data-jump="${r.availableAt ?? r.publishedAt}">View this step</button></article>`,
   )
   .join('')}`
}
