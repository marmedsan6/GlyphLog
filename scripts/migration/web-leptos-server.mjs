import { createServer, request } from 'node:http'
import { readFile } from 'node:fs/promises'
import { extname, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { gzip } from 'node:zlib'

const root = fileURLToPath(new URL('../..', import.meta.url))
const compress = promisify(gzip)
const types = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript',
  '.wasm': 'application/wasm',
  '.css': 'text/css',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
}
const compressedTypes = new Set(['.html', '.js', '.wasm', '.css', '.svg'])

export async function serve(api, port = 0) {
  const upstream = new URL(api)
  if (upstream.protocol !== 'http:' || !['127.0.0.1', 'localhost'].includes(upstream.hostname)) {
    throw new Error('El piloto solo acepta una API HTTP en loopback.')
  }
  const server = createServer(async (req, res) => {
    try {
      const { pathname, search } = new URL(req.url, 'http://localhost')
      if (pathname.startsWith('/api/') || pathname.startsWith('/uploads/')) {
        const proxy = request(new URL(pathname + search, upstream), {
          method: req.method,
          headers: { ...req.headers, host: upstream.host },
        }, (response) => {
          res.writeHead(response.statusCode, response.headers)
          response.pipe(res)
        })
        proxy.on('error', (error) => {
          console.error(error)
          res.writeHead(502).end('API del piloto no disponible')
        })
        req.pipe(proxy)
        return
      }

      const leptos = pathname === '/leptos' || pathname.startsWith('/leptos/')
      const path = leptos ? pathname.slice('/leptos'.length) : pathname
      const dist = resolve(root, 'apps', leptos ? 'web-leptos' : 'web', 'dist')
      const extension = extname(path)
      const file = extension ? resolve(dist, `.${decodeURIComponent(path)}`) : resolve(dist, 'index.html')
      if (!file.startsWith(`${dist}${sep}`)) {
        res.writeHead(404).end()
        return
      }
      const body = await readFile(file)
      const ext = extension || '.html'
      const gzipEnabled = compressedTypes.has(ext)
        && /\bgzip\b/.test(req.headers['accept-encoding'] ?? '')
      const payload = gzipEnabled ? await compress(body) : body
      res.writeHead(200, {
        'Content-Type': types[ext] ?? 'application/octet-stream',
        'Content-Length': payload.length,
        'Cache-Control': 'no-store',
        Vary: 'Accept-Encoding',
        ...(gzipEnabled ? { 'Content-Encoding': 'gzip' } : {}),
      }).end(payload)
    } catch (error) {
      if (error.code === 'ENOENT') {
        res.writeHead(404).end()
      } else {
        console.error(error)
        res.writeHead(500).end('No se pudo servir el piloto')
      }
    }
  })
  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(port, '127.0.0.1', resolve)
  })
  return { server, origin: `http://127.0.0.1:${server.address().port}` }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const { origin } = await serve(process.argv[2], Number(process.argv[3] ?? 18455))
  console.log(`React: ${origin}/collection\nLeptos: ${origin}/leptos/collection`)
}
