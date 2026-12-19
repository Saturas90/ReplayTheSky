import { spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { delimiter, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { workspace } from './workspace.mjs'

const root = fileURLToPath(new URL('../', import.meta.url))
const cwd = join(root, 'crates', 'replay-evidence')
const env = process.env
const mode = process.argv[2]
const testing = ['lint', 'test', 'test-server', 'browser-tests', 'workspace-tests'].includes(mode)
// Prefer the developer's toolchain. This checkout also supports a local rustup install.
if (spawnSync('cargo', ['--version'], { windowsHide: true }).error?.code === 'ENOENT') {
  const tools = join(root, '.local', 'rust-tools')
  const bin = join(tools, 'cargo', 'bin')
  if (!existsSync(join(bin, process.platform === 'win32' ? 'cargo.exe' : 'cargo'))) {
    console.error('Rust is required for this mode. See docs/ui-demo.md for setup.')
    process.exit(1)
  }
  env.CARGO_HOME ??= join(tools, 'cargo')
  env.RUSTUP_HOME ??= join(tools, 'rustup')
  env.PATH = bin + delimiter + env.PATH
}
// Windows locks the running demo executable. Build test servers separately.
if (env.CARGO_TARGET_DIR === undefined) {
  env.CARGO_TARGET_DIR = join(root, '.local', testing ? 'rust-test-target' : 'rust-target')
} else if (testing) {
  env.CARGO_TARGET_DIR = join(env.CARGO_TARGET_DIR, 'rust-test-target')
}

function run(program, ...args) {
  const result = spawnSync(program, args, { cwd, env, stdio: 'inherit', windowsHide: true })
  if (result.error) throw result.error
  if (result.status !== 0) process.exit(result.status ?? 1)
}

const locked = ['--locked', '--offline']
const localDemo = join(root, '.local', 'demo')
if (mode === 'lint') {
  run('cargo', 'fmt', '--check')
  run('cargo', 'clippy', ...locked, '--all-targets', '--', '-D', 'warnings')
} else if (mode === 'test') {
  run('cargo', 'test', ...locked)
  if (existsSync(join(localDemo, 'replay.json'))) {
    run('cargo', 'test', ...locked, '--lib', '--test', 'browser', '--', '--ignored', 'ztf')
  } else console.log('Skipped original ZTF tests. Private .local/demo package absent.')
} else if (mode === 'browser-tests') {
  run('cargo', 'build', ...locked, '--example', 'browser')
  run(process.execPath, 'tests/browser.mjs')
} else if (mode === 'workspace' || mode === 'workspace-tests') {
  run('cargo', 'build', '--quiet', ...locked, '--example', 'workspace')
  if (testing) {
    run(process.execPath, 'tests/workspace.mjs')
  } else {
    const child = workspace(resolve(cwd, env.CARGO_TARGET_DIR), process.argv.slice(3))
    child.stdout.pipe(process.stdout)
    process.once('SIGINT', () => child.kill())
    process.once('SIGTERM', () => child.kill())
    child.on('error', () => {
      console.error('Could not launch the local workspace.')
      process.exitCode = 1
    })
    child.on('exit', (code) => {
      process.exitCode = code ?? 1
    })
  }
} else {
  const ztf = ['--ztf', resolve(root, env.REPLAY_DIR ?? localDemo)]
  const modes = new Map([
    ['ztf', ztf],
    ['test-server', ['--test-port', ...ztf]],
    ['two-epochs', ['--two-epochs']],
    ['pilot', []],
  ])
  const args = modes.get(mode)
  if (!args) throw Error('Unknown Rust demo or test command')
  // Cargo otherwise echoes the private package directory in its command line.
  const quiet = args.includes('--ztf') ? ['--quiet'] : []
  run('cargo', 'run', ...quiet, ...locked, '--example', 'browser', '--', ...args)
}
