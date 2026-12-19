import { isLosslessNumber, parse } from 'lossless-json'

export function decodeJson(
  bytes: Uint8Array,
  projectNumber?: (key: string, token: string) => number | string,
): unknown {
  const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  // lossless-json rejects conflicting duplicates but collapses identical ones.
  // Compare surviving object members with all colons outside JSON strings.
  let members = -1 // the reviver also visits the root
  const data = parse(text, function (this: unknown, key, value) {
    if (!Array.isArray(this)) members++
    if (projectNumber && isLosslessNumber(value)) return projectNumber(key, value.value)
    return value
  })
  for (const [token] of text.matchAll(/"(?:[^"\\]|\\.)*"|:/g)) {
    if (token === ':') members--
  }
  if (members !== 0) throw new Error('Duplicate JSON member')
  return data
}
