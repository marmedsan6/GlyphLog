// Service worker de GlyphLog.
//
// Qué guarda y qué no:
// - Guarda la interfaz: el documento, los ficheros con hash de Vite, las fuentes
//   latinas y los iconos. Sin ellos la app no abre sin cobertura.
// - No guarda NUNCA /api/ ni /uploads/. Son datos de la persona (su biblioteca,
//   sus portadas, sus tokens) y la caché del service worker no se borra al cerrar
//   sesión, así que ahí no entra nada. Los datos que se enseñan sin conexión los
//   persiste la app aparte, y se vacían al cerrar sesión (ver query-persist.ts).
//
// Estrategia:
// - Navegación: red primero, y si falla, el documento cacheado.
// - Ficheros estáticos: caché primero y se refresca en segundo plano.
// - Motor y modelos de voz (/voz/, 35 MB): los guarda la app en su propia caché, solo si la
//   persona acepta descargarlos (ver src/voice/files.ts). Aquí ni se piden ni se borran.
// - Todo lo demás (API incluida): directo a la red, sin tocar.

const VERSION = 'glyphlog-v1'
const VOICE = 'glyphlog-voz-'
const SHELL = `${VERSION}-shell`
const ASSETS = `${VERSION}-assets`

const PRECACHE = ['/', '/manifest.webmanifest', '/icons/icon-192.png', '/favicon.svg']

// Vite pone un hash al nombre de cada fichero, así que la lista no se puede
// escribir aquí: la emite el plugin `glyphlog-sw-assets` al compilar.
async function precacheList() {
  try {
    const response = await fetch('/sw-assets.json', { cache: 'reload' })
    if (!response.ok) return PRECACHE
    const assets = await response.json()
    return [...new Set([...PRECACHE, ...assets])]
  } catch {
    return PRECACHE
  }
}

self.addEventListener('install', (event) => {
  event.waitUntil(
    (async () => {
      const cache = await caches.open(SHELL)
      const urls = await precacheList()
      // Una a una y sin abortar por un fallo: que no se instale por una fuente
      // que dejó de estar disponible sería peor que arrancar sin ella.
      await Promise.all(
        // `reload` evita quedarse con una copia vieja del documento.
        urls.map((url) => cache.add(new Request(url, { cache: 'reload' })).catch(() => undefined))
      )
      await self.skipWaiting()
    })()
  )
})

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((key) => !key.startsWith(VERSION) && !key.startsWith(VOICE))
            .map((key) => caches.delete(key))
        )
      )
      .then(() => self.clients.claim())
  )
})

function cacheable(url) {
  if (url.origin !== self.location.origin) return false
  if (url.pathname.startsWith('/api/')) return false
  if (url.pathname.startsWith('/uploads/')) return false
  if (url.pathname.startsWith('/voz/')) return false
  return true
}

async function networkFirst(request) {
  const cache = await caches.open(SHELL)
  try {
    const response = await fetch(request)
    if (response.ok) await cache.put('/', response.clone())
    return response
  } catch (error) {
    const cached = await cache.match('/')
    if (cached) return cached
    throw error
  }
}

// Descarga y guarda, sin lanzar nunca: quien llama decide qué hacer si falla.
async function refresh(request) {
  try {
    const cache = await caches.open(ASSETS)
    const response = await fetch(request)
    if (response.ok) await cache.put(request, response.clone())
    return response
  } catch {
    return undefined
  }
}

function cacheFirst(event) {
  const { request } = event
  // `waitUntil` tiene que registrarse antes del primer `await` del manejador; si
  // se registra después, el navegador lanza InvalidStateError y da la petición
  // por fallida aunque la copia estuviera ahí.
  const update = refresh(request)
  event.waitUntil(update)

  return (async () => {
    // `ignoreVary` es obligatorio aquí: el servidor manda `Vary: Origin` y la
    // petición que guardó la copia (la precarga) y la que la busca (el script o
    // la hoja de estilos) no llevan las mismas cabeceras, así que sin esto la
    // copia está pero no se encuentra y la app abre en blanco sin red.
    const cached = await caches.match(request, { ignoreVary: true })
    if (cached) return cached
    await update
    const stored = await caches.match(request, { ignoreVary: true })
    if (stored) return stored
    throw new Error('Sin red y sin copia')
  })()
}

self.addEventListener('fetch', (event) => {
  const { request } = event
  if (request.method !== 'GET') return
  const url = new URL(request.url)
  if (!cacheable(url)) return

  if (request.mode === 'navigate') {
    event.respondWith(networkFirst(request))
    return
  }
  event.respondWith(cacheFirst(event))
})
