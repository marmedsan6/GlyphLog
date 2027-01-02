// Auditoría de memoria contra la copia aislada (http://127.0.0.1:8890).
//
// La API tiene 768 MiB sin intercambio. Cada caso arranca con la API recién reiniciada, lanza
// muchas peticiones grandes a la vez y mira el pico del contenedor, sus reinicios y las
// respuestas. También comprueba que los usos legítimos siguen entrando.
//
// Salida: «OK | FALLO | nombre | detalle». Sale con código 1 si hay algún FALLO.
// Nunca imprime contraseñas ni tokens. Borra el gasto de IA de la copia y sus propias cuentas.
//
//   node scripts/auditoria/memoria.mjs             todos los casos
//   SOLO='N1|N2' node scripts/auditoria/memoria.mjs  solo los que casen
import { execFile } from 'node:child_process'
import { randomBytes, randomInt, randomUUID } from 'node:crypto'
import { request } from 'node:http'
import { promisify } from 'node:util'
import { fileURLToPath } from 'node:url'
import { crc32, deflateSync } from 'node:zlib'

const BASE = 'http://127.0.0.1:8890'
const COPIA = fileURLToPath(new URL('copia.sh', import.meta.url))
const copia = async (...orden) => (await promisify(execFile)('bash', [COPIA, ...orden])).stdout
const KIB = 1024
const MIB = 1024 * KIB
/** Margen bajo los 768 MiB: un pico mayor deja sin sitio al resto del uso. */
const TOPE_MIB = 700
const solo = new RegExp(process.env.SOLO ?? '.')
let fallos = 0

const anota = (bien, nombre, detalle) => {
  if (!bien) fallos++
  console.log(`${bien ? 'OK' : 'FALLO'} | ${nombre} | ${detalle}`)
}
const ipNueva = () => `198.51.${randomInt(0, 255)}.${randomInt(1, 255)}`

// ── Peticiones ──────────────────────────────────────────────────────────────

/** Con `http` y un mismo Buffer: cientos de envíos de 12 MB no los copian en este proceso. */
function pedir(metodo, ruta, { token, tipo, cuerpo, ip = ipNueva(), cortar, descarga } = {}) {
  const headers = { 'X-Forwarded-For': ip, Connection: 'close' }
  if (token) headers.Authorization = `Bearer ${token}`
  if (tipo) headers['Content-Type'] = tipo
  if (cuerpo) headers['Content-Length'] = cuerpo.length
  return new Promise((resolver) => {
    const peticion = request(BASE + ruta, { method: metodo, headers, agent: false }, (respuesta) => {
      if (descarga) {
        // Cientos de MB: se cuentan y se mira solo el final, que es lo que dice si está entera.
        let final = ''
        respuesta.on('data', (trozo) => (final = (final + trozo.subarray(-32).toString('latin1')).slice(-32)))
        respuesta.on('end', () => {
          const entera = respuesta.statusCode !== 200 || final.endsWith('"complete":true}')
          resolver({ estado: entera ? respuesta.statusCode : 'incompleta' })
        })
        respuesta.on('error', () => resolver({ estado: 'cortada' }))
        return
      }
      const trozos = []
      respuesta.on('data', (trozo) => trozos.push(trozo))
      respuesta.on('end', () => {
        const texto = Buffer.concat(trozos).toString()
        let datos
        try {
          datos = JSON.parse(texto)
        } catch {
          datos = undefined
        }
        resolver({ estado: respuesta.statusCode, datos })
      })
      respuesta.on('error', () => resolver({ estado: 'cortada' }))
    })
    peticion.setTimeout(180_000, () => peticion.destroy(new Error('plazo')))
    if (cortar) {
      setTimeout(() => {
        resolver({ estado: 'cortada' })
        peticion.destroy()
      }, cortar)
    }
    peticion.on('error', (error) => resolver({ estado: error.code ?? error.message }))
    peticion.end(cuerpo)
  })
}

const conJson = (valor) => ({ tipo: 'application/json', cuerpo: Buffer.from(JSON.stringify(valor)) })
const crudo = (cuerpo) => ({ tipo: 'application/json', cuerpo })

// ── Cuerpos ─────────────────────────────────────────────────────────────────

const ANIDADO = '{"":'.repeat(120) + '0' + '}'.repeat(120)

/** El JSON del informe: objetos diminutos anidados hasta llenar `bytes`. */
function anidado(bytes) {
  const veces = Math.floor((bytes - 2) / (ANIDADO.length + 1))
  return Buffer.from(`[${Array(veces).fill(ANIDADO).join(',')}]`)
}

/** El peor que la API llega a interpretar: casi 100.000 objetos y relleno hasta `bytes`. */
function denso(bytes) {
  const unidades = Array(Math.min(820, Math.floor((bytes - 100) / (ANIDADO.length + 1)))).fill(ANIDADO)
  const lista = unidades.join(',')
  return Buffer.from(`["${'a'.repeat(bytes - lista.length - 5)}",${lista}]`)
}

const FRONTERA = 'frontera-memoria'
function formulario(campos, archivo) {
  const partes = campos.map(([nombre, valor]) =>
    Buffer.from(`--${FRONTERA}\r\nContent-Disposition: form-data; name="${nombre}"\r\n\r\n${valor}\r\n`),
  )
  if (archivo) {
    const [campo, contenido] = archivo
    partes.push(
      Buffer.from(
        `--${FRONTERA}\r\nContent-Disposition: form-data; name="${campo}"; filename="f.jpg"\r\nContent-Type: image/jpeg\r\n\r\n`,
      ),
      contenido,
      Buffer.from('\r\n'),
    )
  }
  partes.push(Buffer.from(`--${FRONTERA}--\r\n`))
  return { tipo: `multipart/form-data; boundary=${FRONTERA}`, cuerpo: Buffer.concat(partes) }
}

/** Solo la firma de un JPEG: basta para llegar al control de tamaño. */
const jpeg = (bytes) => Buffer.concat([Buffer.from('ffd8ffe0', 'hex'), Buffer.alloc(bytes - 4)])

function trozo(tipo, datos) {
  const cuerpo = Buffer.concat([Buffer.from(tipo), datos])
  const largo = Buffer.alloc(4)
  largo.writeUInt32BE(datos.length)
  const suma = Buffer.alloc(4)
  suma.writeUInt32BE(crc32(cuerpo))
  return Buffer.concat([largo, cuerpo, suma])
}

/** Orientación EXIF 6: la foto hay que girarla, y girar necesita otra copia de los píxeles. */
const GIRADA = Buffer.from('49492a00080000000100120103000100000006000000' + '00000000', 'hex')

/** PNG negro (RGB, o RGBA y girado): pesa poco y ocupa ancho×alto×3 o ×4 al decodificarlo. */
function png(lado, { girado = false, pixeles } = {}) {
  const canales = girado ? 4 : 3
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(lado, 0)
  ihdr.writeUInt32BE(lado, 4)
  ihdr.set([8, girado ? 6 : 2, 0, 0, 0], 8)
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    trozo('IHDR', ihdr),
    ...(girado ? [trozo('eXIf', GIRADA)] : []),
    trozo('IDAT', deflateSync(pixeles ?? Buffer.alloc((lado * canales + 1) * lado), { level: 9 })),
    trozo('IEND', Buffer.alloc(0)),
  ])
}

/** PNG de ruido, que no se comprime: una imagen de verdad que ronda los 5 MB. */
function ruido(lado = 1300) {
  const fila = lado * 3 + 1
  const pixeles = randomBytes(fila * lado)
  for (let y = 0; y < lado; y++) pixeles[y * fila] = 0
  return png(lado, { pixeles })
}

// ── Medida ──────────────────────────────────────────────────────────────────

async function estado() {
  const texto = await copia('pico')
  return Object.fromEntries(texto.trim().split(/\s+/).map((par) => par.split('=')))
}

async function recienArrancada() {
  await copia('reiniciar-api')
  for (let intento = 0; intento < 60; intento++) {
    if ((await pedir('GET', '/api/v1/users/me')).estado === 401) return
    await new Promise((seguir) => setTimeout(seguir, 500))
  }
  throw new Error('La API no vuelve a responder')
}

/**
 * Lanza a la vez todas las peticiones de `grupos` contra una API recién arrancada.
 * Cada grupo es { veces, metodo, ruta, opciones, admite: [estados] }. Con varias `oleadas` se
 * repiten sin reiniciar: la memoria que no se suelte se va sumando. Con `enSerie`, las del grupo
 * van una detrás de otra. `durante` corre a la vez y devuelve { bien, detalle }. `despues`
 * espera a que la API termine lo que sigue haciendo por las peticiones cortadas.
 */
async function caso(nombre, grupos, { oleadas = 1, durante, despues: espera = 0 } = {}) {
  if (!solo.test(nombre)) return
  await copia('sql', 'DELETE FROM ai_calls; DELETE FROM ai_usage')
  await recienArrancada()
  const antes = await estado()
  const respuestas = grupos.map(() => [])
  const aparte = durante?.()
  for (let oleada = 0; oleada < oleadas; oleada++) {
    await Promise.all(
      grupos.map(async (grupo, i) => {
        const enviar = () => pedir(grupo.metodo, grupo.ruta, grupo.opciones)
        if (grupo.enSerie) {
          for (let n = 0; n < grupo.veces; n++) respuestas[i].push(await enviar())
          return
        }
        respuestas[i].push(...(await Promise.all(Array.from({ length: grupo.veces }, enviar))))
      }),
    )
  }
  const extra = (await aparte) ?? { bien: true, detalle: '' }
  if (espera) await new Promise((seguir) => setTimeout(seguir, espera))
  const despues = await estado().catch(() => ({}))
  const vivo = (await pedir('GET', '/api/v1/users/me')).estado === 401
  const cuenta = {}
  const inesperadas = []
  respuestas.forEach((lista, i) => {
    const { admite, ruta, detalle } = grupos[i]
    for (const r of lista) {
      cuenta[r.estado] = (cuenta[r.estado] ?? 0) + 1
      const texto = String(r.datos?.detail ?? '')
      if (!admite.includes(r.estado)) inesperadas.push(`${ruta} → ${r.estado} ${texto.slice(0, 80)}`)
      // Un 422 de otro motivo no probaría que la petición llega donde se quiere.
      else if (detalle && r.estado === 422 && !detalle.test(texto))
        inesperadas.push(`${ruta} → 422 «${texto.slice(0, 80)}»`)
    }
  })
  const pico = Math.round(Number(despues.pico) / MIB)
  const reinicio =
    despues.reinicios !== antes.reinicios ||
    despues.arranque !== antes.arranque ||
    despues.oom_kill !== '0'
  const codigos = Object.entries(cuenta)
    .map(([codigo, veces]) => `${codigo}×${veces}`)
    .join(' ')
  anota(
    vivo && !reinicio && pico < TOPE_MIB && inesperadas.length === 0 && extra.bien,
    nombre,
    `pico ${pico} MiB; reinicios ${reinicio ? 'SÍ' : 'no'}; ${codigos}` +
      (extra.detalle ? `; ${extra.detalle}` : '') +
      (inesperadas.length ? `; inesperado: ${inesperadas[0]}` : ''),
  )
}

// ── Cuentas ─────────────────────────────────────────────────────────────────

const cuentas = []
async function cuentaNueva() {
  const clave = `Clave-${randomUUID()}`
  const r = await pedir('POST', '/api/v1/auth/register', {
    ...conJson({ email: `memoria-${randomUUID().slice(0, 12)}@example.com`, password: clave }),
  })
  if (r.estado !== 201) throw new Error(`No se pudo crear la cuenta de pruebas: ${r.estado}`)
  cuentas.push(r.datos.access_token)
  return r.datos.access_token
}

// ── Casos ───────────────────────────────────────────────────────────────────

const token = await cuentaNueva()
const legitima = await cuentaNueva()
const alta = await pedir('POST', '/api/v1/entries/', {
  token,
  ...formulario([['title', 'Testigo de memoria'], ['type', 'game'], ['status', 'watching']]),
})
if (alta.estado !== 201) throw new Error(`No se pudo crear la entrada de pruebas: ${alta.estado}`)
const entrada = alta.datos.id

// Respuestas grandes: una colección de 5.000 entradas con las notas al máximo (unos 25 MB).
const grande = await cuentaNueva()
await pedir('POST', '/api/v1/entries/', {
  token: grande,
  ...formulario([['title', 'base'], ['type', 'game'], ['status', 'watching']]),
})
const duenia = JSON.parse(Buffer.from(grande.split('.')[1], 'base64url')).sub
await copia(
  'sql',
  `INSERT INTO entries SELECT (jsonb_populate_record(e, jsonb_build_object('id', gen_random_uuid(),
     'title', 'relleno ' || g, 'notes', repeat('n', 5000), 'external_source', null, 'external_id', null))).*
   FROM entries e, generate_series(1, 4999) g WHERE e.user_id = '${duenia}' AND e.title = 'base'`,
)
// nginx deja pasar cuatro descargas a la vez: a las demás les responde 429.
const exportar = (veces) => grupo(veces, 'GET', '/api/v1/users/me/export', { token: grande, descarga: true }, veces > 1 ? [200, 429, 503] : [200, 503])
const DEMASIADOS = /demasiados elementos/
const NO_DEMASIADOS = /^(?!.*demasiados)/
const grupo = (veces, metodo, ruta, opciones, admite, detalle) => ({
  veces,
  metodo,
  ruta,
  opciones,
  admite,
  detalle,
})

// N1: perfil sin sesión válida (la reproducción del informe) y con sesión.
const dos = anidado(2 * MIB)
for (const veces of [1, 4, 50]) {
  await caso(`N1 perfil anónimo, 2 MiB anidados, ${veces} a la vez`, [
    grupo(veces, 'PATCH', '/api/v1/users/me', { token: 'x', ...crudo(dos) }, [401]),
  ])
}
await caso('N1 perfil con sesión, 64 KiB densos, 50 a la vez', [
  grupo(50, 'PATCH', '/api/v1/users/me', { token, ...crudo(denso(64 * KIB)) }, [422]),
])

// N2: importación con una cuenta cualquiera.
const cuatro = anidado(4 * MIB - 1)
for (const veces of [2, 50]) {
  await caso(`N2 analizar lista, 4 MiB anidados, ${veces} a la vez`, [
    grupo(veces, 'POST', '/api/v1/import/parse', { token, ...crudo(cuatro) }, [413]),
  ])
}
for (const veces of [6, 50]) {
  await caso(`N2 analizar lista, 2 MiB anidados, ${veces} a la vez`, [
    grupo(veces, 'POST', '/api/v1/import/parse', { token, ...crudo(dos) }, [422], DEMASIADOS),
  ])
}

// El peor cuerpo que sí se interpreta, al máximo de cada ruta con sesión.
const grandes = [
  ['POST', '/api/v1/import/parse', 2 * MIB, [422]],
  ['POST', '/api/v1/import/execute', 4 * MIB, [422, 429]],
  ['POST', '/api/v1/ai/chat', 2 * MIB, [422]],
  ['POST', '/api/v1/recommendations/generate', 128 * KIB, [422]],
  ['POST', '/api/v1/discover/youtube/analyze', 128 * KIB, [422]],
  ['POST', '/api/v1/ai/recommendations', 128 * KIB, [422]],
  ['POST', '/api/v1/ai/youtube', 128 * KIB, [422]],
  ['PUT', `/api/v1/entries/${entrada}`, 128 * KIB, [422]],
]
for (const [metodo, ruta, bytes, admite] of grandes) {
  const nombre = ruta.replace(entrada, '{id}')
  await caso(`${nombre}, ${bytes / KIB} KiB densos, 50 a la vez`, [
    grupo(50, metodo, ruta, { token, ...crudo(denso(bytes)) }, admite, NO_DEMASIADOS),
  ])
}

// Sin sesión: las rutas pequeñas interpretan como mucho 128 KiB; las grandes, nada.
const pequeno = crudo(denso(128 * KIB))
const anonimas = ['auth/register', 'auth/login', 'auth/google', 'auth/recover/request', 'auth/recover/link', 'devices/activate']
await caso('rutas anónimas de cuenta, 128 KiB densos, 50 a la vez cada una', [
  ...anonimas.map((ruta) => grupo(50, 'POST', `/api/v1/${ruta}`, pequeno, [413])),
])
const minimo = crudo(denso(16 * KIB))
// Con 1.000 conexiones nuevas a la vez y la API ocupada interpretando, la cola de escucha de
// 1.024 se llenaba y nginx contestaba 502 a parte: por eso ahora es de 4.096.
await caso('rutas anónimas de cuenta, 16 KiB densos, 200 a la vez cada una', [
  ...anonimas.map((ruta) => grupo(200, 'POST', `/api/v1/${ruta}`, minimo, [422, 429])),
])
await caso('importar sin sesión, 4 MiB, 100 a la vez', [
  grupo(50, 'POST', '/api/v1/import/parse', { token: 'x', ...crudo(dos) }, [401]),
  grupo(50, 'POST', '/api/v1/import/execute', crudo(cuatro), [401]),
])

// Formularios: portada, avatar y alta.
const once = 11 * MIB
const altaGrande = formulario(
  [['title', 'Grande'], ['type', 'game'], ['status', 'watching']],
  ['cover_image', jpeg(once)],
)
const portadaGrande = formulario([], ['cover_image', jpeg(once)])
const avatarGrande = formulario([], ['avatar', jpeg(once)])
const rutas = [
  ['alta', '/api/v1/entries/', altaGrande],
  ['portada', `/api/v1/entries/${entrada}/cover`, portadaGrande],
  ['avatar', '/api/v1/users/me/avatar', avatarGrande],
]
for (const [nombre, ruta, cuerpo] of rutas) {
  await caso(`${nombre} sin sesión, 11 MiB, 50 a la vez`, [
    grupo(50, 'POST', ruta, { token: 'x', ...cuerpo }, [401]),
  ])
  await caso(`${nombre} con sesión, 11 MiB, 50 a la vez`, [
    grupo(50, 'POST', ruta, { token, ...cuerpo }, [422, 429]),
  ])
}
const muchosCampos = formulario(
  Array.from({ length: 999 }, (_, i) => [`c${i}`, 'x'.repeat(11 * KIB)]),
)
await caso('alta con 999 campos de texto (11 MiB), 50 a la vez', [
  grupo(50, 'POST', '/api/v1/entries/', { token, ...muchosCampos }, [422, 429]),
])
const claves = Array.from({ length: 1_200_000 }, (_, i) => i.toString(36)).join('&')
await caso('alta urlencoded con claves diminutas, 50 a la vez', [
  grupo(
    50,
    'POST',
    '/api/v1/entries/',
    { token, tipo: 'application/x-www-form-urlencoded', cuerpo: Buffer.from(claves) },
    [400],
  ),
])

// Todo a la vez, con dos avatares del tamaño máximo (lo legítimo que más memoria gasta).
const avatarMaximo = formulario([], ['avatar', png(4096)])
const mezcla = [
  grupo(2, 'POST', '/api/v1/users/me/avatar', { token: legitima, ...avatarMaximo }, [200]),
  ...grandes.map(([metodo, ruta, bytes, admite]) =>
    grupo(15, metodo, ruta, { token, ...crudo(denso(bytes)) }, [...admite, 503]),
  ),
  ...anonimas.map((ruta) => grupo(15, 'POST', `/api/v1/${ruta}`, minimo, [422, 429])),
  ...rutas.map(([, ruta, cuerpo]) =>
    grupo(15, 'POST', ruta, { token, ...cuerpo }, [422, 429, 503]),
  ),
  grupo(30, 'PATCH', '/api/v1/users/me', { token: 'x', ...crudo(dos) }, [401]),
  exportar(10),
]
await caso('mezcla: todo a la vez, con dos avatares de 4096×4096 y exportaciones', mezcla)
await caso(
  'mezcla en 4 oleadas sin reiniciar',
  mezcla.map((g) => ({ ...g, admite: [...g.admite, 429, 503] })),
  { oleadas: 4 },
)

await caso('exportar una colección grande, 50 a la vez', [exportar(50)])
await caso('listar 100 entradas de una colección grande, 50 a la vez', [
  grupo(50, 'GET', '/api/v1/entries/?limit=100', { token: grande }, [200]),
])
await caso('exportaciones grandes, listas de 2 MiB y portadas de 11 MiB a la vez', [
  exportar(20),
  grupo(30, 'POST', '/api/v1/ai/chat', { token, ...crudo(denso(2 * MIB)) }, [422, 503]),
  grupo(20, 'POST', `/api/v1/entries/${entrada}/cover`, { token, ...portadaGrande }, [422, 429, 503]),
  grupo(2, 'POST', '/api/v1/users/me/avatar', { token: legitima, ...avatarMaximo }, [200, 503]),
])
await caso('legítimo: exportar la colección grande', [exportar(1)])

// ── Usos legítimos ──────────────────────────────────────────────────────────

await caso('legítimo: perfil normal', [
  grupo(1, 'PATCH', '/api/v1/users/me', { token: legitima, ...conJson({ bio: 'Ñ'.repeat(500) }) }, [200]),
])
const notas = 'Una nota de tamaño normal, con eñes y acentos. '.repeat(20)
const lista = Array.from({ length: 500 }, (_, i) => ({
  title: `Obra de memoria ${randomUUID().slice(0, 6)} ${i}`,
  type: 'game',
  status: 'completed',
  rating: 8,
  notes: notas,
  confidence: 0.9,
}))
await caso('legítimo: importación de 500 entradas', [
  grupo(1, 'POST', '/api/v1/import/execute', { token: legitima, ...conJson({ entries: lista }) }, [200]),
])
// 500 líneas: el análisis admite como mucho 20 bloques de 30.
const exportacion = `Death Note - Completado - "9/10" - ${'nota larga, '.repeat(108)}\n`.repeat(500)
await caso('legítimo: análisis de una lista de 660 kB en 500 líneas', [
  grupo(
    1,
    'POST',
    '/api/v1/import/parse',
    { token: legitima, ...conJson({ source: 'text', content: exportacion }) },
    [200],
  ),
])
const FOTO = ruido()
await caso('legítimo: foto de portada de 5 MB en un alta', [
  grupo(
    1,
    'POST',
    '/api/v1/entries/',
    {
      token: legitima,
      ...formulario(
        [['title', 'Portada de 5 MB'], ['type', 'game'], ['status', 'watching']],
        ['cover_image', FOTO],
      ),
    },
    [201],
  ),
])
await caso('legítimo: 9 portadas de 5 MB a la vez', [
  grupo(
    9,
    'POST',
    `/api/v1/entries/${entrada}/cover`,
    { token, ...formulario([], ['cover_image', FOTO]) },
    [200],
  ),
])

await caso('18 portadas de 4096×4096 con transparencia y giradas, a la vez', [
  grupo(
    18,
    'POST',
    `/api/v1/entries/${entrada}/cover`,
    { token, ...formulario([], ['cover_image', png(4096, { girado: true })]) },
    [200],
  ),
])

// ── Máximo de entradas, con todos los campos al límite ──────────────────────

const sujeto = (sesion) => JSON.parse(Buffer.from(sesion.split('.')[1], 'base64url')).sub
const CONTROL = 'repeat(chr(1), 5000)'
const ANCHO = `'https://' || repeat('😀', 492)`
const GENEROS = `(SELECT json_agg(lpad(i::text, 2, '0') || repeat('😀', 48)) FROM generate_series(1, 30) i)`

/** 5.000 entradas: el título escapa a seis bytes por letra; géneros y portada pesan cuatro. */
async function cuentaLlena(notas) {
  const sesion = await cuentaNueva()
  await pedir('POST', '/api/v1/entries/', {
    token: sesion,
    ...formulario([['title', 'base'], ['type', 'game'], ['status', 'watching']]),
  })
  const campos = `'title', repeat(chr(1), 490) || lpad(g::text, 8, '0'), 'notes', ${notas},
    'genres', ${GENEROS}, 'cover_image', ${ANCHO}, 'rating', 9, 'year', 2000,
    'progress_total', 99999999, 'current_progress', 1, 'external_source', null, 'external_id', null`
  await copia(
    'sql',
    `INSERT INTO entries SELECT (jsonb_populate_record(e, jsonb_build_object('id', gen_random_uuid(), ${campos}))).*
     FROM entries e, generate_series(1, 4999) g WHERE e.user_id = '${sujeto(sesion)}' AND e.title = 'base';
     UPDATE entries SET title = repeat(chr(1), 498), notes = ${notas}, genres = ${GENEROS},
       cover_image = ${ANCHO}, rating = 9 WHERE user_id = '${sujeto(sesion)}' AND title = 'base'`,
  )
  return sesion
}

const llena = await cuentaLlena(CONTROL)
const llenas = [llena, await cuentaLlena("'nota'"), await cuentaLlena("'nota'")]
// Un historial largo (200.000 avances en 40 días) y una conversación de 30 MB.
const conversacion = randomUUID()
await copia(
  'sql',
  `INSERT INTO progress_events (id, entry_id, user_id, previous_value, current_value, unit, source, event_type, recorded_at)
     SELECT gen_random_uuid(), e.id, e.user_id, 0, 1, 'hours', 'web', 'update', now() - g * interval '1 day'
     FROM entries e, generate_series(0, 39) g WHERE e.user_id = '${sujeto(llena)}';
   INSERT INTO conversations (id, user_id, title) VALUES ('${conversacion}', '${sujeto(llena)}', 'larga');
   INSERT INTO chat_messages (id, conversation_id, role, content, created_at)
     SELECT gen_random_uuid(), '${conversacion}', 'user', repeat(chr(1), 100000), now() + g * interval '1 ms'
     FROM generate_series(1, 300) g`,
)
// Una exportación mediana: unos 53 MB. La de `llena` ronda los 350 MB.
const ancha = await cuentaNueva()
await pedir('POST', '/api/v1/entries/', {
  token: ancha,
  ...formulario([['title', 'base'], ['type', 'game'], ['status', 'watching']]),
})
await copia(
  'sql',
  `INSERT INTO entries SELECT (jsonb_populate_record(e, jsonb_build_object('id', gen_random_uuid(),
     'title', 'relleno ' || g, 'notes', repeat('ñ', 5000), 'external_source', null, 'external_id', null))).*
   FROM entries e, generate_series(1, 4999) g WHERE e.user_id = '${sujeto(ancha)}' AND e.title = 'base'`,
)

const descargar = (veces, sesion, admite, opciones = {}) =>
  grupo(veces, 'GET', '/api/v1/users/me/export', { token: sesion, descarga: true, ...opciones }, veces > 1 ? [...admite, 429] : admite)
const portada = (veces, sesion, ruta = 'me', admite = [200, 503]) =>
  grupo(veces, 'GET', `/api/v1/home/${ruta}`, { token: sesion }, admite)

await caso('P1 exportar 5.000 entradas con notas de control', [descargar(1, llena, [200])], {
  despues: 3000,
})
await caso('P1 exportar 5.000 entradas con notas de control, 10 a la vez', [
  descargar(10, llena, [200, 503]),
])
await caso('P1 legítimo: exportar 53 MB', [descargar(1, ancha, [200])])
for (const [nombre, sesion] of [['de control', llena], ['de 53 MB', ancha]]) {
  const cortada = descargar(15, sesion, ['cortada'], { cortar: 200 })
  await caso(`P2 15 exportaciones ${nombre} cortadas a los 200 ms, en serie`, [{ ...cortada, enSerie: true }], {
    despues: 8000,
  })
  await caso(`P2 15 exportaciones ${nombre} cortadas a los 200 ms, a la vez`, [cortada], {
    despues: 8000,
  })
}
await caso('P2 una descarga válida tras 6 cortadas, sin reiniciar', [
  { ...descargar(6, llena, ['cortada'], { cortar: 200 }), enSerie: true },
  descargar(2, ancha, [200]),
])
await caso('P3 30 portadas personales a la vez con 5.000 entradas', [portada(30, llena)])
await caso('P3 30 «Para ti» a la vez con 5.000 entradas', [portada(30, llena, 'for-you')])
await caso('P3 tres cuentas llenas piden portada y «Para ti» a la vez', [
  ...llenas.flatMap((sesion) => [portada(10, sesion), portada(10, sesion, 'for-you')]),
])
await caso('listar 100 entradas al límite, 200 a la vez', [
  grupo(200, 'GET', '/api/v1/entries/?limit=100', { token: llena }, [200]),
])
await caso('estadísticas e historial de una cuenta llena, 50 a la vez', [
  grupo(50, 'GET', '/api/v1/stats/overview', { token: llena }, [200]),
])
await caso('conversación de 30 MB, 50 a la vez', [
  grupo(50, 'GET', `/api/v1/ai/conversations/${conversacion}`, { token: llena }, [200, 503]),
])

// P4: seis cuentas con cuatro análisis cada una, con el modelo tardando 40 s.
const analistas = []
for (let i = 0; i < 6; i++) analistas.push(await cuentaNueva())
const falso = (ruta, cuerpo) =>
  fetch(`http://127.0.0.1:18990/__control/${ruta}`, { method: 'POST', body: JSON.stringify(cuerpo ?? {}) })
const relleno = Buffer.alloc(2 * MIB - 100, ' ')
const lenta = crudo(Buffer.concat([Buffer.from('{"source":"text","content":"Death Note"}'), relleno]))
await falso('modo', { openai: { espera: 40_000 } })
await caso(
  'P4 un alta normal durante 24 análisis lentos',
  analistas.map((sesion) => grupo(4, 'POST', '/api/v1/import/parse', { token: sesion, ...lenta }, [200])),
  {
    durante: async () => {
      await new Promise((seguir) => setTimeout(seguir, 8000))
      const desde = Date.now()
      const r = await pedir('POST', '/api/v1/entries/', {
        token: legitima,
        ...formulario([['title', `Durante el análisis ${randomUUID()}`], ['type', 'game'], ['status', 'watching']]),
      })
      const ms = Date.now() - desde
      return { bien: r.estado === 201 && ms < 1000, detalle: `alta → ${r.estado} en ${ms} ms` }
    },
  },
)
await falso('reiniciar')

// P5: JSON denso a las rutas de entradas, sin sesión y con ella.
for (const [quien, sesion, admite] of [['sin sesión', 'x', [401]], ['con sesión', token, [422, 503]]]) {
  await caso(`P5 editar y marcar progreso ${quien}, 128 KiB densos, 500 a la vez cada una`, [
    grupo(500, 'PUT', `/api/v1/entries/${entrada}`, { token: sesion, ...pequeno }, admite),
    grupo(500, 'POST', `/api/v1/entries/${entrada}/progress`, { token: sesion, ...pequeno }, admite),
    grupo(500, 'POST', `/api/v1/entries/${entrada}/progress/reset`, { token: sesion, ...pequeno }, admite),
  ])
}

await caso(
  'todo a la vez con tres cuentas llenas',
  [
    ...llenas.flatMap((sesion) => [portada(10, sesion), portada(10, sesion, 'for-you')]),
    descargar(3, ancha, [200, 503]),
    descargar(3, llena, [200, 503]),
    grupo(10, 'GET', `/api/v1/ai/conversations/${conversacion}`, { token: llena }, [200, 503]),
    grupo(30, 'GET', '/api/v1/entries/?limit=100', { token: llena }, [200]),
    // Sin Bedrock en la copia, el chat lee la colección y falla después.
    grupo(5, 'POST', '/api/v1/ai/chat', { token: llena, ...conJson({ messages: [{ role: 'user', content: 'Hola' }] }) }, [200, 429, 500, 503]),
    grupo(5, 'POST', '/api/v1/recommendations/generate', { token: llena, ...conJson({}) }, [200, 429, 503]),
    grupo(2, 'POST', '/api/v1/users/me/avatar', { token: legitima, ...avatarMaximo }, [200, 503]),
    grupo(15, 'POST', `/api/v1/entries/${entrada}/cover`, { token, ...portadaGrande }, [422, 429, 503]),
    grupo(30, 'POST', '/api/v1/ai/chat', { token, ...crudo(denso(2 * MIB)) }, [422, 503]),
    grupo(100, 'PUT', `/api/v1/entries/${entrada}`, { token, ...pequeno }, [422, 503]),
    ...anonimas.map((ruta) => grupo(30, 'POST', `/api/v1/${ruta}`, minimo, [422, 429])),
  ],
  { oleadas: 2, despues: 3000 },
)

// El tope de entradas, por el alta y por la importación.
const lleno = await pedir('POST', '/api/v1/entries/', {
  token: llena,
  ...formulario([['title', 'La 5.001'], ['type', 'game'], ['status', 'watching']]),
})
anota(
  lleno.estado === 422 && /máximo de 5000 entradas/.test(lleno.datos?.detail ?? ''),
  'con 5.000 entradas, el alta se rechaza con un motivo claro',
  `${lleno.estado} «${lleno.datos?.detail ?? ''}»`,
)
const importada = await pedir('POST', '/api/v1/import/execute', {
  token: llena,
  ...conJson({ entries: [{ title: 'La 5.001 importada', type: 'game', status: 'completed', confidence: 0.9 }] }),
})
anota(
  importada.datos?.created === 0 && /máximo de 5000/.test(importada.datos?.errors?.[0]?.error ?? ''),
  'con 5.000 entradas, la importación no añade ninguna',
  `${importada.estado} creadas ${importada.datos?.created}, errores ${importada.datos?.errors?.length}`,
)

console.log((await copia('medir')).trim())
for (const sesion of cuentas) {
  await pedir('DELETE', '/api/v1/users/me', { token: sesion, ...conJson({ confirmation: 'BORRAR' }) })
}
console.log(fallos ? `\n${fallos} FALLO(S)` : '\nTodo OK')
process.exit(fallos ? 1 : 0)
