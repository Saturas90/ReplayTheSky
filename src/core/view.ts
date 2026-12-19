export interface Direction {
  raDeg: number
  decDeg: number
}
export interface Position extends Direction {
  instrument: string
  radiusArcsec: number
  confidence: number
  frame: string
  circularId: string
  url: string
  availableAt: number
}
export type ImageKind = 'Template' | 'Science' | 'Difference'
export interface Stamp {
  kind: ImageKind
  src: string | null
  sourceUrl: string
}
export interface Observation extends Direction {
  objectId: string
  candid: string
  url: string
  band: string
  mag: number
  magError: number
  observedAt: number
  availableAt: number
  separation: number | null
  inside: boolean | null
  cutouts: Stamp[]
}
export interface Report {
  circularId: string
  url: string
  label: string
  availableAt: number
  publishedAt: number
  positions: Position[]
  mention?: { objectId: string; candid: string | null }
}
export interface CaseView {
  name: string
  mission: string
  type: string
  position: Position | null
  reports: Report[]
  detections: Observation[]
}
export interface Sample extends Direction {
  id: string
  type: 'X-ray' | 'Gamma-ray' | 'Optical'
}
export interface Snapshot {
  at: number
  start: number
  end: number
  windowEnd: number
  fov: number
  events: CaseView[]
  markers: Sample[]
  milestones: { label: string; at: number }[]
}
