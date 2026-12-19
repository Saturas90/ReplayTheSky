import { z } from 'zod'
import { loadDemo } from '../adapters/demo'
import { createDemoServer } from './http'

const port = Number(process.env.PORT ?? 4173)
if (!Number.isInteger(port) || port <= 0 || port > 65535) throw new Error('Invalid PORT')
try {
  const demo = loadDemo(process.env.REPLAY_DIR ?? '.local/demo')
  const server = createDemoServer(demo)
  server.listen(port, '127.0.0.1', () => console.log('ReplayTheSky · http://127.0.0.1:' + port + '/'))
} catch (error) {
  const issue = error instanceof z.ZodError ? error.issues[0] : undefined
  const detail = issue ? ' (' + issue.path.join('.') + ', ' + issue.code + ')' : ''
  console.error('Cannot open demo. Check replay.json and sample-markers.json' + detail)
  process.exitCode = 1
}
