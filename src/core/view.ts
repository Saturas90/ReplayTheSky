export interface Direction {
  raDeg: number
  decDeg: number
}
export interface Position extends Direction {
  ordinal: number
  fieldId: string
  overview: { x: number; y: number }
  instrument: string
  radiusArcsec: number
  confidence: number
  frame: string
  circularId: string
  url: string
  availableAt: number | null
}
export type ImageKind = 'Template' | 'Science' | 'Difference'
export interface IrsaProvenance {
  fetchedAt: string
  availableAt: null
  archiveSha256: string
  member: string
  memberSha256: string
  pid: string
  packetJd: string
  measurementJd: string
  fid: number
  programid: number
  jdstartref: number
  jdendref: number
  product: {
    file: string
    gzipSha256: string
    fitsSha256: string
    pixelsSha256: string
    invalid: number
    invalidMask: string
  }
  preview: { file: string; sha256: string; low: number; high: number }
  native: string
  render: string
  stretch: string
}
export interface Stamp {
  kind: ImageKind
  src: string | null
  sourceUrl: string
  note: string
  receivedAt: number | null
  provider?: 'ZTF via IRSA'
  provenance?: IrsaProvenance | null
}
export interface Observation extends Direction {
  assessment: 'proposed' | 'supported'
  objectId: string
  candid: string
  url: string
  band: string
  mag: number
  magError: number
  observedAt: number
  observedNs: number
  availableAt: number | null
  separation: number | null
  inside: boolean | null
  cutouts: Stamp[]
}
export interface Report {
  circularId: string
  url: string
  label: string
  availableAt: number | null
  publishedAt: number
  positions: Position[]
  points: SkyLocation[]
  mention?: { objectId: string; candid: string | null }
}
export type SkyLocation = Omit<Position, 'radiusArcsec'> & {
  radiusArcsec: number | null
}
export type SkyVector = [number, number, number]
export interface SmallCircle {
  base: SkyVector
  east: SkyVector
  north: SkyVector
}
export type FieldLayer = SkyLocation & { circle: SmallCircle | null; refines: string | null }
export interface CaseView {
  name: string
  openedAt: number
  instruments: string[]
  mission: string
  type: string
  position: Position | null
  point?: SkyLocation
  directions: SkyLocation[]
  fieldLayers: FieldLayer[]
  unmappedReason: string | null
  reports: Report[]
  detections: Observation[]
}
export interface Sample extends Direction {
  id: string
  type: 'X-ray' | 'Gamma-ray' | 'Optical'
}
export type Policy =
  | { mode: 'synthetic'; clock: 'received' }
  | { mode: 'strict'; clock: 'public' | 'received' }
  | { mode: 'reconstruction'; clock: 'public' }

export type Snapshot = Policy & {
  source: 'rust-pilot' | 'rust-two-epochs' | 'rust-ztf' | 'rust-irsa'
  revision: string
  at: number
  /** Remainder after integer UTC milliseconds, in nanoseconds. */
  ns: number
  axis: 'knowledge' | 'observation'
  notices: { circularId: string; publishedAt: number }[]
  /** Exposure display cutoff within the fixed delivery snapshot at `at`. */
  observed?: number
  observedNs?: number
  start: number
  end: number
  windowEnd: number
  fov: number
  events: CaseView[]
  markers: Sample[]
  milestones: { label: string; at: number; ns?: number }[]
}
