import { spawnSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { cpSync, existsSync, mkdtempDisposableSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { LosslessNumber, stringify } from 'lossless-json'
import { aroundAll, expect, test } from 'vitest'

const a1 = 'fixtures/a/position.json'
let root: string

aroundAll(async (runSuite) => {
  using dir = mkdtempDisposableSync(join(tmpdir(), 'replay-probe-'))
  root = dir.path
  // Stage an allowlist outside the checkout. The guard and case files stay outside the app.
  for (const path of [
    'package.json',
    'src/app/probe.ts',
    'src/adapters/json.ts',
    'src/adapters/position.ts',
    'src/core/position.ts',
    'node_modules/tsx',
    'node_modules/esbuild',
    'node_modules/@esbuild',
    'node_modules/lossless-json',
    'node_modules/zod',
    a1,
  ]) {
    cpSync(path, join(root, 'app', path), { recursive: true, dereference: true })
  }
  cpSync('tests/core/probe-network-guard.cjs', join(root, 'guard.cjs'))
  await runSuite()
})

function run(args: string[], status = 0) {
  const marker = join(root, randomUUID())
  const child = spawnSync(
    process.execPath,
    [
      '--permission',
      `--allow-fs-read=${root}`,
      `--allow-fs-write=${marker}`,
      '--allow-worker',
      '--allow-child-process',
      '--disable-warning=SecurityWarning',
      '--require',
      join(root, 'guard.cjs'),
      '--import',
      'tsx',
      ...args,
    ],
    {
      cwd: join(root, 'app'),
      env: { PROBE_NETWORK_MARKER: marker, TSX_DISABLE_CACHE: '1' },
      encoding: 'utf8',
    },
  )
  if (child.error) throw child.error
  expect(child.status, child.stderr).toBe(status)
  if (existsSync(marker)) throw new Error('Network attempt in probe process')
  return child
}

function probe(document?: string, status = 0) {
  using dir = mkdtempDisposableSync(join(root, 'case-'))
  const path = document === undefined ? a1 : join(dir.path, 'input.json')
  if (document !== undefined) writeFileSync(path, document)
  const { stdout, stderr } = run(['src/app/probe.ts', path], status)
  expect(status === 0 ? stderr : stdout).toBe('')
  return JSON.parse(status === 0 ? stdout : stderr)
}

test('A1 emits only the position cone without optical evidence or later reports', () => {
  expect(JSON.parse(readFileSync(join(root, 'app', a1), 'utf8'))).toStrictEqual({
    origin: 'GCN/44075/FXT',
    shape: 'circle',
    frame: 'J2000',
    raDeg: 149.9287,
    decDeg: 0.4177,
    radius: { value: 10, unit: 'arcsec' },
    confidence: 0.9,
    stationary: true,
  })
  expect(probe()).toStrictEqual({
    origin: 'GCN/44075/FXT',
    raDeg: 149.9287,
    decDeg: 0.4177,
    radiusArcsec: 10,
  })
})

const centre = { origin: 'CONTROL/08', raDeg: 21.875, decDeg: -34.25 }
const a6 = {
  ...centre,
  shape: 'circle',
  frame: 'J2000',
  radius: { value: 15, unit: 'arcsec' },
  confidence: 0.95,
  stationary: true,
}

test('A6 uses the supplied file, origin, coordinates and radius', () => {
  expect(probe(JSON.stringify(a6))).toStrictEqual({ ...centre, radiusArcsec: 15 })
})

test('a moving target defers with a reason and exits successfully', () => {
  expect(probe(JSON.stringify({ ...a6, stationary: false }))).toStrictEqual({
    deferred: true,
    reason: expect.stringMatching(/stationary/i),
  })
})

test.each([
  ['$', '{', /JSON/i],
  ['decDeg', stringify({ ...a6, decDeg: new LosslessNumber('90.000000000000001') })!, /dec/i],
] as const)('rejects invalid %s without emitting a request', (path, input, reason) => {
  expect(probe(input, 1)).toStrictEqual({ ok: false, path, reason: expect.stringMatching(reason) })
})

test.each([
  ['node:net', 'connect'],
  ['node:dns/promises', 'resolve4'],
])('a caught %s denial still fails the offline check', (module, method) => {
  // Invalid port and host arguments also prevent real traffic if the guard breaks.
  const source = `import { ${method} as attempt } from '${module}'; try { await attempt(-1) } catch {}`
  expect(() => run(['--input-type=module', '--eval', source])).toThrow(
    'Network attempt in probe process',
  )
})
