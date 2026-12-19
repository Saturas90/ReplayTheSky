import { spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { resolve } from 'node:path'

export function workspace(target, args = []) {
  const name = process.platform === 'win32' ? 'workspace.exe' : 'workspace'
  const child = spawn(resolve(target, 'debug/examples', name), args, {
    stdio: ['pipe', 'pipe', 'inherit'],
    windowsHide: true,
  })
  // One fresh secret per process. Keep it out of argument lists, files and the environment.
  child.stdin.end(randomBytes(32).toString('hex'))
  return child
}
