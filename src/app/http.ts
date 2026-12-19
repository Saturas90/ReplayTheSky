import { readFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import type { loadDemo } from '../adapters/demo'
import { snapshot } from '../core/snapshot'

const assets = new Map([
  ['/', ['src/web/index.html', 'text/html; charset=utf-8']],
  ['/main.js', ['dist/main.js', 'text/javascript; charset=utf-8']],
  ['/main.css', ['dist/main.css', 'text/css; charset=utf-8']],
  ['/inter-latin-wght-normal.woff2', ['dist/inter-latin-wght-normal.woff2', 'font/woff2']],
])

export function createDemoServer({ replay, images }: ReturnType<typeof loadDemo>) {
  return createServer(async (req, res) => {
    res.setHeader('Cache-Control', 'no-store')
    res.setHeader('X-Content-Type-Options', 'nosniff')
    res.setHeader('Referrer-Policy', 'no-referrer')
    res.setHeader('Cross-Origin-Resource-Policy', 'same-origin')
    res.setHeader(
      'Content-Security-Policy',
      "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'",
    )
    function send(code: number, type = 'text/plain', body: string | Buffer = '') {
      res.writeHead(code, { 'Content-Type': type })
      res.end(body)
    }
    const host = '127.0.0.1:' + req.socket.localPort
    const { origin, 'sec-fetch-site': site } = req.headers
    if (
      req.headersDistinct.host?.length !== 1 ||
      req.headers.host !== host ||
      (origin !== undefined && origin !== 'http://' + host) ||
      (site !== undefined && site !== 'same-origin' && site !== 'none')
    ) {
      return send(403)
    }
    if (req.method !== 'GET') return send(405)
    const target = req.url ?? ''
    const [path] = target.split('?')
    if (path === '/api/view') {
      const params = new URLSearchParams(target.slice(path.length))
      const input = params.get('at')
      const step = params.get('step')
      if (
        params.size !== Number(input !== null) + Number(step !== null) ||
        (input !== null && (!/^\d+$/.test(input) || !Number.isSafeInteger(Number(input)))) ||
        (step !== null && step !== 'prev' && step !== 'next')
      )
        return send(400)
      const view = snapshot(replay, input === null ? undefined : Number(input), step ?? undefined)
      return send(200, 'application/json', JSON.stringify(view))
    }
    if (path.startsWith('/api/cutouts/')) {
      const cutoff = Number(new URLSearchParams(target.slice(path.length)).get('at'))
      if (!Number.isSafeInteger(cutoff)) return send(404)
      const eligible = snapshot(replay, cutoff).events.some((e) =>
        e.detections.some((d) => d.cutouts.some((c) => c.src === target)),
      )
      const stamp = eligible && images.get(target)
      return stamp ? send(200, 'image/png', stamp) : send(404)
    }
    const asset = assets.get(path)
    if (!asset) return send(404)
    try {
      return send(200, asset[1], await readFile(asset[0]))
    } catch {
      return send(404)
    }
  })
}
