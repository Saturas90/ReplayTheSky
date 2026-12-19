import { decodePosition } from '../adapters/position.ts'
import { decidePosition } from '../core/position.ts'

const position = decodePosition(process.argv[2] ?? '')
if (position.ok) {
  console.log(JSON.stringify(decidePosition(position.value)))
} else {
  console.error(JSON.stringify(position))
  process.exitCode = 1
}
