import { createHash } from 'node:crypto'
import { lstatSync, readFileSync, realpathSync } from 'node:fs'
import { join } from 'node:path'
import { crc32, inflateSync } from 'node:zlib'
import { isLosslessNumber, parse } from 'lossless-json'

// Callers supply fixed filenames or an independently reconstructed stamp name.
function read(dir: string, file: string, limit: number) {
  const root = realpathSync(dir)
  if (root.startsWith('\\\\')) throw new Error('A local demo directory is required')
  const path = join(root, file)
  const stat = lstatSync(path)
  if (!stat.isFile() || stat.size > limit || realpathSync(path) !== path)
    throw new Error('Invalid local file')
  return readFileSync(path)
}

export function readData(dir: string, file: 'replay.json' | 'sample-markers.json') {
  const text = new TextDecoder('utf-8', { fatal: true }).decode(read(dir, file, 5 * 1024 * 1024))
  // lossless-json catches conflicting duplicates. Count members too, since it
  // otherwise accepts repeated keys with identical values.
  let members = -1 // the reviver also visits the root
  const data = parse(text, function (this: unknown, key, value) {
    if (!Array.isArray(this)) members++
    if (!isLosslessNumber(value)) return value
    return key === 'candid' || key === 'circularId' ? value.value : Number(value.value)
  })
  for (const [token] of text.matchAll(/"(?:[^"\\]|\\.)*"|:/g)) {
    if (token === ':') members--
  }
  if (members !== 0) throw new Error('Duplicate JSON member')
  return data
}

// The supplied stamps are non-interlaced, 63 × 63, 8-bit grayscale PNGs.
// Validate this narrow format and its bounded scanlines, retaining the original bytes.
const header = Buffer.from('89504e470d0a1a0a0000000d494844520000003f0000003f080000000072344f03', 'hex')
const trailer = Buffer.from('0000000049454e44ae426082', 'hex')
function validRaster(png: Buffer) {
  if (!png.subarray(0, header.length).equals(header) || !png.subarray(-trailer.length).equals(trailer))
    return false
  const chunks: Buffer[] = []
  const end = png.length - trailer.length
  let offset = header.length
  while (offset < end) {
    const body = offset + 8
    const next = body + png.readUInt32BE(offset)
    if (
      next + 4 > end ||
      png.toString('latin1', offset + 4, body) !== 'IDAT' ||
      crc32(png.subarray(offset + 4, next)) !== png.readUInt32BE(next)
    )
      return false
    chunks.push(png.subarray(body, next))
    offset = next + 4
  }
  const rows = inflateSync(Buffer.concat(chunks), { maxOutputLength: 63 * 64 })
  if (rows.length !== 63 * 64) return false
  for (let i = 0; i < rows.length; i += 64) if (rows[i] > 4) return false
  return true
}

export function readStamp(dir: string, filename: string, hash: string) {
  try {
    if (!lstatSync(join(dir, 'cutouts')).isDirectory()) return null
    const bytes = read(dir, filename, 64 * 1024)
    if (createHash('sha256').update(bytes).digest('hex') === hash && validRaster(bytes)) return bytes
  } catch {
    // Missing, unreadable or damaged stamps have the same per-slot fallback.
  }
  return null
}
