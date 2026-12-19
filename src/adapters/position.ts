import { lstatSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { LosslessNumber } from 'lossless-json'
import { z } from 'zod'
import { normalizePosition, type PositionResult } from '../core/position.ts'
import { decodeJson } from './json.ts'

const decimal = z.instanceof(LosslessNumber, { error: 'Expected a JSON number' })
const label = z.string().min(1)
const envelope = z.object({
  origin: label,
  frame: label,
  shape: label,
  stationary: z.boolean(),
  raDeg: decimal,
  decDeg: decimal,
  confidence: decimal,
  radius: z.object({ value: decimal, unit: z.string() }).nullable(),
})

export function decodePosition(path: string): PositionResult {
  let bytes: Uint8Array
  const unreadable = { ok: false, path: 'path', reason: 'Expected a readable local file' } as const
  try {
    const file = resolve(path)
    if (file.startsWith('\\\\') || !lstatSync(file).isFile()) return unreadable
    bytes = readFileSync(file)
  } catch {
    return unreadable
  }

  let data: unknown
  try {
    data = decodeJson(bytes)
  } catch {
    return { ok: false, path: '$', reason: 'Expected valid UTF-8 JSON with unique member names' }
  }
  const parsed = envelope.safeParse(data)
  if (!parsed.success) {
    const issue = parsed.error.issues[0]
    return { ok: false, path: issue.path.join('.') || '$', reason: issue.message }
  }
  return normalizePosition(parsed.data)
}
