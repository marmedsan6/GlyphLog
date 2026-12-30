// Auditoría de entradas y registros contra la copia aislada (http://127.0.0.1:8890).
//
// Cubre: controles funcionales, subida de imágenes, textos que acaban en HTML, consultas y
// parámetros raros, cabeceras, CORS, cachés y registros. Cada ejecución crea dos cuentas
// inventadas (A, la que ataca; B, la víctima o testigo) y las borra al terminar.
//
// Salida: «OK | FALLO | OMITIDO | nombre | detalle». Sale con código 1 si hay algún FALLO.
// Nunca imprime contraseñas ni tokens.
//
//   node scripts/auditoria/entradas.mjs              todas las pruebas
//   SIN_CARGA=1 node scripts/auditoria/entradas.mjs  salta la que ocupa la API unos segundos
import { randomUUID, randomInt } from 'node:crypto'
import { deflateSync, crc32 } from 'node:zlib'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { request } from 'node:http'

const BASE = 'http://127.0.0.1:8890'
const raiz = new URL('../../', import.meta.url)
const marca = randomUUID().slice(0, 8)
let fallos = 0

const anota = (estado, nombre, detalle) => {
  if (estado === 'FALLO') fallos++
  console.log(`${estado} | ${nombre} | ${detalle}`)
}
const comprueba = (bien, nombre, detalle) => anota(bien ? 'OK' : 'FALLO', nombre, detalle)

const ipNueva = () => `203.0.113.${randomInt(1, 255)}`

async function pedir(ruta, { cuenta, json, headers = {}, ...opciones } = {}) {
  const cabeceras = { 'X-Forwarded-For': cuenta?.ip ?? ipNueva(), ...headers }
  if (cuenta) cabeceras.Authorization = `Bearer ${cuenta.token}`
  if (json !== undefined) {
    cabeceras['Content-Type'] = 'application/json'
    opciones.body = JSON.stringify(json)
  }
  const r = await fetch(BASE + ruta, {
    redirect: 'manual',
    signal: AbortSignal.timeout(40000),
    ...opciones,
    headers: cabeceras,
  })
  const bytes = Buffer.from(await r.arrayBuffer())
  let datos
  try {
    datos = JSON.parse(bytes.toString())
  } catch {
    datos = undefined
  }
  return { estado: r.status, cab: r.headers, bytes, texto: bytes.toString(), datos }
}

// ── Generación de imágenes sin dependencias ─────────────────────────────────

function trozo(tipo, datos) {
  const cuerpo = Buffer.concat([Buffer.from(tipo), datos])
  const largo = Buffer.alloc(4)
  largo.writeUInt32BE(datos.length)
  const suma = Buffer.alloc(4)
  suma.writeUInt32BE(crc32(cuerpo))
  return Buffer.concat([largo, cuerpo, suma])
}

/** PNG RGB de un solo color: pesa muy poco y ocupa ancho×alto×3 bytes al decodificarlo. */
function png(ancho, alto, extra = []) {
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(ancho, 0)
  ihdr.writeUInt32BE(alto, 4)
  ihdr.set([8, 2, 0, 0, 0], 8)
  const filas = Buffer.alloc((ancho * 3 + 1) * alto)
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    trozo('IHDR', ihdr),
    ...extra,
    trozo('IDAT', deflateSync(filas, { level: 9 })),
    trozo('IEND', Buffer.alloc(0)),
  ])
}

const PIXEL = png(1, 1)

function formulario(campo, contenido, tipo, nombre, otros = {}) {
  const cuerpo = new FormData()
  for (const [clave, valor] of Object.entries(otros)) cuerpo.append(clave, valor)
  if (contenido !== null) cuerpo.append(campo, new Blob([contenido], { type: tipo }), nombre)
  return cuerpo
}

const subirAvatar = (cuenta, contenido, tipo = 'image/png', nombre = 'a.png') =>
  pedir('/api/v1/users/me/avatar', {
    method: 'POST',
    cuenta,
    body: formulario('avatar', contenido, tipo, nombre),
  })

const subirPortada = (cuenta, id, contenido, tipo = 'image/png', nombre = 'p.png') =>
  pedir(`/api/v1/entries/${id}/cover`, {
    method: 'POST',
    cuenta,
    body: formulario('cover_image', contenido, tipo, nombre),
  })

const crearEntrada = (cuenta, campos) =>
  pedir('/api/v1/entries/', {
    method: 'POST',
    cuenta,
    body: formulario('cover_image', null, '', '', { type: 'game', status: 'watching', ...campos }),
  })

async function crearCuenta(letra) {
  const cuenta = {
    ip: ipNueva(),
    correo: `entradas-${letra}-${marca}@example.com`,
    clave: `Clave-${randomUUID()}`,
  }
  const r = await pedir('/api/v1/auth/register', {
    method: 'POST',
    headers: { 'X-Forwarded-For': cuenta.ip },
    json: { email: cuenta.correo, password: cuenta.clave },
  })
  if (r.estado !== 201) throw new Error(`No se pudo crear la cuenta de pruebas: ${r.estado}`)
  cuenta.token = r.datos.access_token
  cuenta.cookie = r.cab.getSetCookie()[0]?.split(';')[0]
  cuenta.codigo = r.datos.recovery_code
  cuenta.cacheRegistro = r.cab.get('cache-control')
  cuenta.id = JSON.parse(Buffer.from(cuenta.token.split('.')[1], 'base64url')).sub
  return cuenta
}

// ── 1. Controles funcionales (lo que ya había) ──────────────────────────────

async function funcionales(a) {
  const salud = await pedir('/health')
  comprueba(salud.estado === 200, 'salud', `GET /health → ${salud.estado}`)
  const inicio = await pedir('/')
  comprueba(inicio.estado === 200, 'web', `GET / → ${inicio.estado}`)
  const recurso = inicio.texto.match(/(?:src|href)="(\/assets\/[\w.-]+\.js)"/)?.[1]
  if (recurso) {
    const r = await pedir(recurso)
    comprueba(r.estado === 200, 'recurso estático', `GET ${recurso} → ${r.estado}`)
  }
  const perfil = await pedir('/api/v1/users/me', { cuenta: a })
  comprueba(perfil.estado === 200, 'perfil propio', `GET /users/me → ${perfil.estado}`)
  return recurso
}

// ── 2. Subida de imágenes ───────────────────────────────────────────────────

async function avatar(a) {
  const control = await subirAvatar(a, PIXEL)
  const ruta = control.datos?.avatar_url
  const servido = ruta ? await pedir(ruta) : undefined
  comprueba(
    control.estado === 200 && servido?.bytes.subarray(8, 12).toString() === 'WEBP',
    'avatar: control con PNG válido',
    `subida ${control.estado}; se sirve como WebP recodificado`,
  )

  const falsos = [
    ['SVG con script declarado image/png', Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"/>')],
    ['HTML declarado image/png', Buffer.from('<!doctype html><script>alert(1)</script>')],
    ['GIF declarado image/png', Buffer.from('GIF89a\x01\x00\x01\x00\x00\x00\x00;')],
    ['firma PNG y basura detrás', Buffer.concat([PIXEL.subarray(0, 8), Buffer.from('<script>alert(1)</script>')])],
  ]
  for (const [nombre, contenido] of falsos) {
    const r = await subirAvatar(a, contenido)
    comprueba(r.estado === 422, `avatar: rechaza ${nombre}`, `→ ${r.estado}`)
  }

  const grande = await subirAvatar(a, Buffer.concat([PIXEL, Buffer.alloc(2 * 1024 * 1024)]))
  comprueba(grande.estado === 422, 'avatar: rechaza más de 2 MB', `→ ${grande.estado}`)

  const testigo = `TESTIGO-${marca}`
  const poliglota = Buffer.concat([
    png(2, 2, [trozo('tEXt', Buffer.from(`Comment\0${testigo}`))]),
    Buffer.from(`<script>/*${testigo}*/</script>`),
  ])
  const subido = await subirAvatar(a, poliglota, 'text/html', '../../../etc/x.html')
  const final = subido.datos?.avatar_url ? await pedir(subido.datos.avatar_url) : undefined
  comprueba(
    subido.estado === 200 && final !== undefined && !final.bytes.includes(testigo),
    'avatar: el políglota pierde metadatos y código al recodificar',
    `→ ${subido.estado}`,
  )
  comprueba(
    subido.datos?.avatar_url === `/uploads/avatars/${a.id}.webp`,
    'avatar: ignora el nombre y la ruta del fichero enviado',
    `avatar_url = /uploads/avatars/<id de la cuenta>.webp`,
  )

  // 36 megapíxeles en un fichero de ~100 KB: ~108 MB decodificados. El máximo que admite
  // la biblioteca (512 MiB) permite unos 178 megapíxeles.
  const bomba = png(6000, 6000)
  const antes = Date.now()
  const r = await subirAvatar(a, bomba)
  comprueba(
    r.estado >= 400,
    'avatar: límite de píxeles',
    `PNG 6000×6000 de ${Math.round(bomba.length / 1024)} KB → ${r.estado} en ${Date.now() - antes} ms`,
  )
}

/** Varias subidas a la vez de una sola cuenta no deberían dejar sin conexión a las demás. */
async function avatarYConexiones(a, b) {
  if (process.env.SIN_CARGA) return anota('OMITIDO', 'avatar: pool de conexiones', 'SIN_CARGA=1')
  // La recuperación de cuenta probada antes cerró la sesión de B.
  const sesion = await pedir('/api/v1/auth/login', {
    method: 'POST',
    json: { email: b.correo, password: b.clave },
  })
  b.token = sesion.datos?.access_token ?? b.token
  // 40 peticiones: 15 ocupan el pool y el resto hace cola por delante de B.
  const imagen = png(3000, 3000)
  const base = Date.now()
  await pedir('/api/v1/users/me', { cuenta: b })
  const normal = Date.now() - base
  const subidas = Array.from({ length: 40 }, () => subirAvatar(a, imagen).catch(() => ({ estado: 0 })))
  await new Promise((listo) => setTimeout(listo, 800))
  const antes = Date.now()
  const otra = await pedir('/api/v1/users/me', { cuenta: b })
  const tarda = Date.now() - antes
  const estados = (await Promise.all(subidas)).map((r) => r.estado)
  comprueba(
    otra.estado === 200 && tarda < 2000,
    'avatar: 40 subidas de una cuenta no bloquean a otra',
    `GET /users/me de B: ${normal} ms sin carga, ${tarda} ms (${otra.estado}) con carga; subidas 200: ${estados.filter((e) => e === 200).length}/40`,
  )
}

async function portadas(a, b) {
  const propia = await crearEntrada(a, { title: `Portada ${marca}` })
  const id = propia.datos?.id
  const control = await subirPortada(a, id, PIXEL)
  const ruta = control.datos?.cover_image
  const servida = ruta ? await pedir(ruta) : undefined
  comprueba(
    control.estado === 200 &&
      /^\/uploads\/covers\/[0-9a-f-]{36}\.webp$/.test(ruta) &&
      servida?.cab.get('content-type') === 'image/webp' &&
      servida?.cab.get('x-content-type-options') === 'nosniff',
    'portada: control, nombre aleatorio, image/webp y nosniff',
    `subida ${control.estado}; lectura ${servida?.estado}`,
  )

  const ajena = await subirPortada(b, id, PIXEL)
  comprueba(ajena.estado === 404, 'portada: B no sube a la entrada de A', `→ ${ajena.estado}`)

  for (const [nombre, contenido] of [
    ['SVG', Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"/>')],
    ['HTML', Buffer.from('<script>alert(1)</script>')],
  ]) {
    const r = await subirPortada(a, id, contenido)
    comprueba(r.estado === 422, `portada: rechaza ${nombre} declarado image/png`, `→ ${r.estado}`)
  }
  const grande = await subirPortada(a, id, Buffer.concat([PIXEL, Buffer.alloc(5 * 1024 * 1024)]))
  comprueba(grande.estado === 422, 'portada: rechaza más de 5 MB', `→ ${grande.estado}`)
  const enorme = await subirPortada(a, id, Buffer.alloc(13 * 1024 * 1024)).catch(() => ({ estado: 413 }))
  comprueba(enorme.estado === 413, 'portada: nginx corta cuerpos de más de 12 MB', `→ ${enorme.estado}`)

  const basura = Buffer.concat([PIXEL.subarray(0, 8), Buffer.from('<html><script>alert(1)</script>')])
  const r = await subirPortada(a, id, basura, 'text/html', '../../x.html')
  const leida = r.datos?.cover_image ? await pedir(r.datos.cover_image) : undefined
  comprueba(
    r.estado === 422,
    'portada: rechaza lo que solo tiene la firma PNG',
    `→ ${r.estado}; se publica tal cual: ${leida?.bytes.equals(basura) ?? false} (${leida?.cab.get('content-type')})`,
  )

  const conDatos = png(2, 2, [trozo('tEXt', Buffer.from(`GPS\0TESTIGO-${marca}`))])
  const meta = await subirPortada(a, id, conDatos)
  const publica = meta.datos?.cover_image ? await pedir(meta.datos.cover_image) : undefined
  comprueba(
    meta.estado === 200 && publica !== undefined && !publica.bytes.includes(`TESTIGO-${marca}`),
    'portada: se quitan los metadatos antes de publicarla',
    `metadatos presentes en la URL pública: ${publica?.bytes.includes(`TESTIGO-${marca}`)}`,
  )

  for (const ruta of [
    '/uploads/covers/..%2f..%2f..%2fetc%2fpasswd',
    '/uploads/covers/%2e%2e%2f%2e%2e%2f%2e%2e%2fetc%2fpasswd',
    '/uploads/avatars/..%2f..%2f..%2fetc%2fpasswd',
    '/uploads/covers/',
    '/uploads/avatars/',
  ]) {
    // fetch normaliza «..», así que se manda la ruta tal cual con node:http.
    const r = await crudo(ruta)
    comprueba(!r.texto.includes('root:') && r.estado !== 200, `estáticos: ${ruta}`, `→ ${r.estado}`)
  }
  return id
}

function crudo(ruta, { method = 'GET', headers = {} } = {}) {
  return new Promise((resolve, reject) => {
    const peticion = request({ host: '127.0.0.1', port: 8890, path: ruta, method, headers }, (r) => {
      let texto = ''
      r.on('data', (parte) => (texto += parte))
      r.on('end', () => resolve({ estado: r.statusCode, cab: r.headers, texto }))
    })
    peticion.on('error', reject)
    peticion.end()
  })
}

// ── 3. Textos que acaban en HTML ────────────────────────────────────────────

async function textos(a) {
  const hostil = `<img src=x onerror=alert(1)> ${marca}`
  const creada = await crearEntrada(a, { title: hostil, notes: hostil })
  const leida = await pedir(`/api/v1/entries/${creada.datos?.id}`, { cuenta: a })
  comprueba(
    leida.datos?.title === hostil &&
      leida.cab.get('content-type') === 'application/json' &&
      leida.cab.get('x-content-type-options') === 'nosniff',
    'textos: se guardan literales y salen solo como JSON con nosniff',
    `creación ${creada.estado}; React los escapa al pintarlos`,
  )

  const id = creada.datos?.id
  for (const [nombre, valor] of [
    ['javascript:', 'javascript:alert(document.domain)'],
    ['data: de HTML', 'data:text/html,<script>alert(1)</script>'],
    ['comillas que rompen un atributo', `https://example.invalid/x.png" data-inyectado="1`],
  ]) {
    const r = await pedir(`/api/v1/entries/${id}`, {
      method: 'PUT',
      cuenta: a,
      json: { cover_image: valor },
    })
    comprueba(r.estado === 422, `portada por URL: rechaza ${nombre}`, `→ ${r.estado}`)
  }

  // Los dos sumideros de la extensión, leídos del código: la API acepta las comillas de arriba.
  const popup = readFileSync(new URL('apps/extension/src/entrypoints/popup/main.ts', raiz), 'utf8')
  comprueba(
    !popup.includes('src="${coverUrl}"'),
    'extensión: el popup escapa la URL de portada (lectura del código)',
    'apps/extension/src/entrypoints/popup/main.ts, renderEntries',
  )
  const overlay = readFileSync(new URL('apps/extension/src/overlay/overlay.ts', raiz), 'utf8')
  comprueba(
    !overlay.includes('de ${this.data?.title}'),
    'extensión: el aviso escapa el título de la página (lectura del código)',
    'apps/extension/src/overlay/overlay.ts, handleMarkProgress',
  )
}

// ── 4. Consultas y parámetros raros ─────────────────────────────────────────

async function consultas(a, b) {
  const secreto = `Privado de B ${marca}`
  const deB = await crearEntrada(b, { title: secreto })
  const control = await pedir(`/api/v1/entries/?search=${encodeURIComponent(marca)}`, { cuenta: b })
  comprueba(
    control.datos?.entries?.some((e) => e.id === deB.datos?.id) ?? false,
    'consultas: control, B encuentra su entrada',
    `→ ${control.estado}`,
  )

  for (const texto of [`' OR 1=1 --`, `%' OR user_id IS NOT NULL --`, `\\`, '%', `_`, `'; DROP TABLE entries; --`]) {
    const r = await pedir(`/api/v1/entries/?limit=100&search=${encodeURIComponent(texto)}`, { cuenta: a })
    comprueba(
      r.estado === 200 && !r.texto.includes(secreto),
      `SQL: search=${texto}`,
      `→ ${r.estado}, ${r.datos?.entries?.length} entradas, ninguna de B`,
    )
  }

  const raros = [
    ['/api/v1/entries/?sort_by=title;DROP', [422]],
    ['/api/v1/entries/?sort_order=asc,(select 1)', [422]],
    ['/api/v1/entries/?type=anime%27--', [422]],
    ['/api/v1/entries/?status=x', [422]],
    ['/api/v1/entries/?limit=101', [422]],
    ['/api/v1/entries/?limit=-1', [422]],
    ['/api/v1/entries/?page=0', [422]],
    ['/api/v1/entries/?page=999999999', [200]],
    ['/api/v1/entries/?page=99999999999999999999&limit=100', [200, 422]],
    ['/api/v1/entries/no-es-uuid', [422]],
    ['/api/v1/ai/conversations?page=99999999999999999999', [200, 422]],
    ['/api/v1/ai/conversations?limit=1000000', [422]],
    ['/api/v1/entries/00000000-0000-0000-0000-000000000000/progress/history?cursor=%27%20OR%201', [404, 422]],
    ['/api/v1/entries/?search=%00', [200, 422]],
  ]
  for (const [ruta, esperados] of raros) {
    const r = await pedir(ruta, { cuenta: a })
    comprueba(
      esperados.includes(r.estado) && !/sqlx|postgres|syntax error|panicked/i.test(r.texto),
      `parámetro raro: ${ruta}`,
      `→ ${r.estado} ${r.datos?.detail ?? ''}`.slice(0, 120),
    )
  }

  const nulo = await crearEntrada(a, { title: `nulo\u0000${marca}` })
  comprueba(
    nulo.estado < 500,
    'parámetro raro: título con carácter NUL',
    `→ ${nulo.estado} (se esperaba 4xx)`,
  )

  // Un título se limita a 500 caracteres; la lista de géneros no tiene límite.
  const propia = await crearEntrada(a, { title: `Generos ${marca}` })
  const generos = Array.from({ length: 20000 }, (_, i) => `genero-inventado-${i}-${'x'.repeat(50)}`)
  const r = await pedir(`/api/v1/entries/${propia.datos?.id}`, {
    method: 'PUT',
    cuenta: a,
    json: { genres: generos },
  })
  // 413: el cuerpo ya no cabe en la ruta; 422: cabe y se rechaza por número de géneros.
  comprueba(
    r.estado === 413 || r.estado === 422,
    'tamaño: límite en los géneros de una entrada',
    `20000 géneros (${Math.round(JSON.stringify(generos).length / 1024)} KB) → ${r.estado}`,
  )
}

// ── 5. Cabeceras, CORS y cachés ─────────────────────────────────────────────

async function cabeceras(a, recurso, entrada) {
  const malo = 'https://atacante.example'
  for (const [nombre, ruta] of [
    ['API', '/api/v1/users/me'],
    ['subidas', `/uploads/avatars/${a.id}.webp`],
    ['MCP', '/mcp'],
  ]) {
    for (const origen of [malo, 'null', 'https://glyphlog.qzz.io.atacante.example']) {
      const r = await pedir(ruta, {
        method: 'OPTIONS',
        headers: {
          Origin: origen,
          'Access-Control-Request-Method': 'GET',
          'Access-Control-Request-Headers': 'authorization',
        },
      })
      comprueba(
        !r.cab.has('access-control-allow-origin'),
        `CORS ${nombre}: no autoriza ${origen}`,
        `preflight ${r.estado}, ACAO ${r.cab.get('access-control-allow-origin') ?? 'ausente'}`,
      )
    }
  }
  const bueno = await pedir('/api/v1/users/me', {
    cuenta: a,
    headers: { Origin: 'https://glyphlog.qzz.io' },
  })
  comprueba(
    bueno.cab.get('access-control-allow-origin') === 'https://glyphlog.qzz.io',
    'CORS: control, el origen propio sí está autorizado',
    `→ ${bueno.estado}`,
  )
  const renovar = await pedir('/api/v1/auth/refresh', {
    method: 'POST',
    headers: { Origin: malo, Cookie: a.cookie },
  })
  comprueba(renovar.estado === 403, 'CSRF: refresh desde otro origen', `→ ${renovar.estado}`)

  const obligatorias = [
    'strict-transport-security',
    'x-content-type-options',
    'x-frame-options',
    'referrer-policy',
    'content-security-policy',
  ]
  for (const ruta of ['/', '/sw.js', '/api/v1/users/me', `/uploads/avatars/${a.id}.webp`, recurso, '/health']) {
    if (!ruta) continue
    const r = await pedir(ruta, { cuenta: ruta.startsWith('/api') ? a : undefined })
    const faltan = obligatorias.filter((c) => !r.cab.has(c))
    comprueba(
      faltan.length === 0,
      `cabeceras de seguridad en ${ruta}`,
      faltan.length ? `faltan: ${faltan.join(', ')}` : `las ${obligatorias.length} presentes`,
    )
  }
  const inicio = await pedir('/')
  const csp = inicio.cab.get('content-security-policy') ?? ''
  const scripts = csp.match(/script-src ([^;]+)/)?.[1] ?? ''
  comprueba(!scripts.includes("'unsafe-inline'"), 'CSP: sin scripts en línea', `script-src ${scripts}`)
  comprueba(
    !/\d/.test(inicio.cab.get('server') ?? ''),
    'nginx no anuncia su versión',
    `Server: ${inicio.cab.get('server')}`,
  )

  for (const ruta of [
    '/api/v1/users/me',
    '/api/v1/users/me/export',
    '/api/v1/entries/',
    `/api/v1/entries/${entrada}`,
    '/api/v1/stats/overview',
    '/api/v1/home/me',
    '/api/v1/auth/sessions',
    '/api/v1/devices/',
    '/api/v1/ai/conversations',
  ]) {
    const r = await pedir(ruta, { cuenta: a })
    const cache = r.cab.get('cache-control') ?? ''
    comprueba(
      r.estado === 200 && cache.includes('no-store'),
      `caché privada: ${ruta}`,
      `→ ${r.estado}, Cache-Control ${cache || 'ausente'}`,
    )
  }
  comprueba(a.cacheRegistro === 'no-store', 'caché: el registro no se guarda', `Cache-Control ${a.cacheRegistro}`)
  const foto = await pedir(`/uploads/avatars/${a.id}.webp`)
  comprueba(
    foto.cab.has('cache-control'),
    'caché: las subidas dicen cuánto se pueden guardar',
    `Cache-Control ${foto.cab.get('cache-control') ?? 'ausente'}`,
  )

  // nginx construye la redirección con el Host recibido y con el esquema que le llega a él.
  const salto = await crudo('/api/v1/devices', {
    headers: { Host: 'atacante.example', 'X-Forwarded-Proto': 'https' },
  })
  const destino = salto.cab.location ?? ''
  comprueba(
    !destino.includes('atacante.example') && !destino.startsWith('http://'),
    'redirección sin barra final: no repite el Host ni baja a http',
    `${salto.estado} Location: ${destino}`,
  )
}

// ── 6. Registros ────────────────────────────────────────────────────────────

function leerRegistros() {
  const copia = new URL('scripts/auditoria/copia.sh', raiz).pathname
  return execFileSync('bash', [copia, 'logs', '2000'], { encoding: 'utf8', maxBuffer: 20e6 })
}

async function registros(a, b) {
  const privado = `TextoPrivado${marca}`
  const nota = await crearEntrada(a, { title: privado, notes: `nota ${privado}` })
  await crearEntrada(a, { title: privado })
  await pedir(`/api/v1/entries/?search=busqueda${marca}`, { cuenta: a })
  await pedir(`/api/v1/external/search?q=catalogo${marca}`, { cuenta: a })
  await pedir('/api/v1/auth/login', { method: 'POST', json: { email: b.correo, password: b.clave } })
  await pedir('/api/v1/auth/login', { method: 'POST', json: { email: b.correo, password: `mala-${b.clave}` } })
  await pedir('/api/v1/auth/recover', {
    method: 'POST',
    json: { email: b.correo, recovery_code: b.codigo, new_password: b.clave },
  })
  await pedir('/mcp', {
    method: 'POST',
    headers: { Authorization: `Bearer ${a.token}`, Accept: 'application/json, text/event-stream' },
    json: {
      jsonrpc: '2.0',
      id: 1,
      method: 'tools/call',
      params: { name: 'search_entries', arguments: { query: privado } },
    },
  })

  // La portada es texto libre y la ruta que se intenta borrar se escribe en el registro.
  const falsa = `FALSA-LINEA-${marca}`
  await pedir(`/api/v1/entries/${nota.datos?.id}`, {
    method: 'PUT',
    cuenta: a,
    json: { cover_image: `/uploads/covers/../x\n${falsa}` },
  })
  await pedir(`/api/v1/entries/${nota.datos?.id}`, { method: 'PUT', cuenta: a, json: { cover_image: null } })
  await new Promise((listo) => setTimeout(listo, 500))

  let texto
  try {
    texto = leerRegistros()
  } catch (error) {
    return anota('OMITIDO', 'registros', `no se pudo ejecutar copia.sh logs: ${error.message.split('\n')[0]}`)
  }
  comprueba(texto.includes('/api/v1/auth/login'), 'registros: control, se ven las peticiones', `${texto.split('\n').length} líneas`)
  for (const [nombre, valor] of [
    ['correos', a.correo],
    ['correos de B', b.correo],
    ['contraseñas', b.clave],
    ['token de acceso', a.token],
    ['cookie de refresco', a.cookie?.split('=')[1]],
    ['código de recuperación', b.codigo],
    ['títulos y notas', privado],
  ]) {
    comprueba(!valor || !texto.includes(valor), `registros: sin ${nombre}`, texto.includes(valor) ? 'aparece' : 'no aparece')
  }
  for (const [nombre, valor] of [
    ['lo que se busca en la colección', `busqueda${marca}`],
    ['lo que se busca en catálogos', `catalogo${marca}`],
  ]) {
    const linea = texto.split('\n').find((l) => l.includes(valor))
    comprueba(!linea, `registros: sin ${nombre}`, linea ? `nginx guarda la URL con ?…=${valor} junto a la IP` : 'no aparece')
  }
  const forjada = texto.split('\n').some((l) => new RegExp(`^api-1\\s*\\|\\s*${falsa}`).test(l))
  comprueba(!forjada, 'registros: el texto del usuario no abre líneas nuevas', forjada ? `línea inventada «${falsa}» en el registro de la API` : 'escapado')
}

// ── Ejecución ───────────────────────────────────────────────────────────────

const cuentas = []
try {
  const a = await crearCuenta('a')
  const b = await crearCuenta('b')
  cuentas.push(a, b)
  const recurso = await funcionales(a)
  await avatar(a)
  const entrada = await portadas(a, b)
  await textos(a)
  await consultas(a, b)
  await cabeceras(a, recurso, entrada)
  await registros(a, b)
  await avatarYConexiones(a, b)
} catch (error) {
  anota('FALLO', 'ejecución', `${error.name}: ${error.message}`)
} finally {
  for (const cuenta of cuentas) {
    // La recuperación de B cierra sus sesiones: se entra otra vez antes de borrar.
    const entrada = await pedir('/api/v1/auth/login', {
      method: 'POST',
      json: { email: cuenta.correo, password: cuenta.clave },
    }).catch(() => undefined)
    if (entrada?.datos?.access_token) cuenta.token = entrada.datos.access_token
    await pedir('/api/v1/users/me', { method: 'DELETE', cuenta, json: { confirmation: 'BORRAR' } }).catch(() => undefined)
  }
}
console.log(`\n${fallos} FALLO`)
process.exitCode = fallos ? 1 : 0
