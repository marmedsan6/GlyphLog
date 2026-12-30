// Prueba de carga de la etapa 7. Exclusiva para la copia de auditoría: el destino está escrito
// aquí, no se acepta otro ni se siguen redirecciones. La única petición a producción es el
// GET /health de vigilancia, que sirve para abortar.
//
//   node carga.mjs --control                  siembra y comprueba cada ruta una vez
//   node carga.mjs --confirmo                 escalones normales y con proveedores lentos
//   node carga.mjs --twitch                   5 búsquedas a la vez con Twitch a 2 s (sin carga)
//   node carga.mjs --limpiar                  borra lo sembrado
//
// Opciones: --escalones 50,200,500,1000  --lentos 200,1000  --segundos 40  --usuarios 400
//           --pausa 1 (segundos de media que multiplica la espera de 0,5 a 2 s; 0 = sin pausa)
import http from 'node:http'
import { createHash, createHmac } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'
import { parseArgs, promisify } from 'node:util'
import { execFile } from 'node:child_process'
import { monitorEventLoopDelay } from 'node:perf_hooks'
import { setTimeout as dormir } from 'node:timers/promises'

const directorio = new URL('.', import.meta.url)
const cadena = { type: 'string' }, marca = { type: 'boolean' }
const { values: args } = parseArgs({ options: {
  escalones: cadena, lentos: cadena, segundos: cadena, usuarios: cadena, pausa: cadena,
  control: marca, confirmo: marca, limpiar: marca, twitch: marca,
}})

const ENTRADAS = 300 // por cuenta; las 100 primeras en curso
const LOTE_MAXIMO = 1000 // cuentas reservadas: es lo que borra --limpiar
const BASE_OBRA = 1_900_000_000 // ids de catálogo inventados, fuera de los reales
const PLAZO = 20_000 // ms que espera cada petición
const POOL = 15 // max_connections de la API (main.rs)
const MIB = 1024

function entero(nombre, valor, maximo) {
  const n = Number(valor)
  if (!Number.isInteger(n) || n < 0 || n > maximo) throw Error('Valor inválido de --' + nombre)
  return n
}
const lista = (nombre, texto) => texto.split(',').filter(Boolean).map((t) => entero(nombre, t, 1000))
const escalones = lista('escalones', args.escalones ?? '50,200,500,1000')
const lentos = lista('lentos', args.lentos ?? '200,1000')
const segundos = entero('segundos', args.segundos ?? 40, 40) // + 20 s de drenaje = 60 s como mucho
const usuarios = entero('usuarios', args.usuarios ?? 400, LOTE_MAXIMO)
const pausa = Number(args.pausa ?? 1)
if (!Number.isFinite(pausa) || pausa < 0) throw Error('Pausa inválida')
if ([...escalones, ...lentos].some((n) => n > 50) && !args.control && !args.twitch && !args.limpiar && !args.confirmo)
  throw Error('Más de 50 clientes exige --confirmo')
if ((escalones.length + lentos.length) * (segundos + PLAZO / 1000) > 600)
  throw Error('Más de 10 minutos de carga')

// ── Copia ──────────────────────────────────────────────────────────────────────────────
async function copia(argumentos, plazo = 30_000) {
  try {
    return await promisify(execFile)('bash', ['copia.sh', ...argumentos],
      { cwd: directorio, timeout: plazo, maxBuffer: 64 * MIB * MIB })
  } catch (e) {
    throw Error('copia.sh ' + argumentos[0] + ' falló: ' + (e.stderr?.split('\n')[0] || e.code))
  }
}
const sql = async (consulta, plazo) => (await copia(['sql', consulta], plazo)).stdout

const PROVEEDORES = ['anilist', 'igdb', 'twitch', 'simkl', 'trakt', 'steam']
async function control(ruta = '', cuerpo) {
  const r = await fetch('http://127.0.0.1:18990/__control' + ruta, {
    method: cuerpo ? 'POST' : 'GET', body: cuerpo && JSON.stringify(cuerpo),
    redirect: 'error', signal: AbortSignal.timeout(5000),
  })
  return r.json()
}
// Twitch se deja sin retraso: el falso da tokens de 3600 s, la API les resta una hora y no los
// guarda, así que cada búsqueda pediría uno en fila. El de verdad dura semanas y no se repite.
const retrasar = (espera) =>
  control('/modo', Object.fromEntries(PROVEEDORES.map((p) => [p, { espera: p === 'twitch' ? 0 : espera }])))

// ── Vigilancia y freno ─────────────────────────────────────────────────────────────────
const freno = new AbortController()
const vigilancia = { fallosSeguidos: 0, salud: [], libre: [], activa: true }
const memoriaLibre = () =>
  Number(readFileSync('/proc/meminfo', 'utf8').match(/MemAvailable:\s+(\d+)/)[1]) / MIB / MIB

async function mirarSalud() {
  const t = performance.now()
  let bien = false
  try {
    const r = await fetch('http://127.0.0.1:8880/health',
      { redirect: 'manual', signal: AbortSignal.timeout(1000) })
    await r.arrayBuffer()
    bien = r.status === 200 && performance.now() - t <= 1000
  } catch { /* cuenta como fallo */ }
  return { bien, ms: performance.now() - t }
}

async function vigilar() {
  while (vigilancia.activa && !freno.signal.aborted) {
    const inicio = performance.now()
    const salud = await mirarSalud()
    const libre = memoriaLibre()
    vigilancia.salud.push(salud)
    vigilancia.libre.push(libre)
    vigilancia.fallosSeguidos = salud.bien ? 0 : vigilancia.fallosSeguidos + 1
    if (vigilancia.fallosSeguidos >= 2)
      freno.abort('producción no respondió 200 en 1 s dos veces seguidas')
    else if (libre < 2) freno.abort('quedan ' + libre.toFixed(2) + ' GiB disponibles')
    await dormir(Math.max(0, 2000 - (performance.now() - inicio)))
  }
}

// ── Siembra ────────────────────────────────────────────────────────────────────────────
// Espacio reservado y reproducible. El correo por sí solo nunca autoriza la limpieza.
const cuentasSql = (cantidad) => `select i, md5('gl-carga-v1-u'||i)::uuid uid,
  'carga-gl-v1-'||i||'@example.com' correo from generate_series(1,${cantidad}) i`

// Obra con la forma que guarda la API (work.rs): así la ficha compone lo mismo que con datos
// reales, incluido el cruce de obras relacionadas con las 300 entradas del usuario.
const obraSql = (fuente) => {
  const comun = `'url','https://example.invalid/obra/'||j,'fixture','gl-carga-v1'`
  if (fuente === 'simkl') return `jsonb_build_object(${comun},
    'ratings', jsonb_build_array(
      jsonb_build_object('provider','imdb','value',8.1,'scale',10,'votes',500),
      jsonb_build_object('provider','my_anime_list','value',8.4,'scale',10,'votes',900)))`
  return `jsonb_build_object(${comun}, 'kind','anime', 'total',100, 'airing','finished',
    'synopsis', repeat('Sinopsis inventada para la carga. ',35),
    'genres', jsonb_build_array('Adventure','Drama'), 'studios', jsonb_build_array('Estudio'),
    'ratings', jsonb_build_array(
      jsonb_build_object('provider','anilist','value',81,'scale',100,'votes',1000)),
    'people', (select jsonb_agg(jsonb_build_object('name','Voz '||k,'role','Personaje '||k))
      from generate_series(1,12) k),
    'related', (select jsonb_agg(jsonb_build_object('relation','sequel','kind','anime',
      'external_id',(${BASE_OBRA}+((j+k)%300)+1)::text,'title','Carga relacionada '||k,
      'other_titles','[]'::jsonb,'year',2024,'progress_total',12)) from generate_series(1,12) k))`
}

async function sembrar() {
  const obras = ['anilist', 'simkl'].map((f) => `
    insert into works(source,external_id,data,fetched_at)
      select '${f}',(${BASE_OBRA}+j)::text,${obraSql(f)},now() from generate_series(1,${ENTRADAS}) j
      on conflict(source,external_id) do update set data=excluded.data, fetched_at=now();`).join('')
  await sql(`begin;
    create temp table lote on commit drop as ${cuentasSql(usuarios)};
    insert into users(id,email) select uid,correo from lote on conflict(id) do nothing;
    do $$ begin if exists(select from lote join users on id=uid where email<>correo)
      then raise exception 'Colisión de cuenta'; end if; end $$;
    insert into auth_sessions(id,user_id,family_id,token_hash,expires_at)
      select gen_random_uuid(),uid,gen_random_uuid(),sha256(gen_random_uuid()::text::bytea),now()+interval '1 day'
      from lote where not exists(select from auth_sessions where user_id=uid and revoked_at is null
        and expires_at>now()+interval '2 hours');
    ${obras}
    insert into entries(id,user_id,title,type,status,rating,genres,progress_unit,progress_total,
      current_progress,external_source,external_id,created_at)
      select md5('gl-carga-v1-e'||i||'-'||j)::uuid,uid,'Carga '||i||' / '||j,'anime',
        (case when j<=100 then 'watching' else 'completed' end)::entry_status,
        8,'["Adventure","Drama"]','episodes',100,case when j<=100 then 3 else 100 end,
        'anilist',(${BASE_OBRA}+j)::text,now()-j*interval '1 day'
      from lote cross join generate_series(1,${ENTRADAS}) j on conflict(id) do nothing;
    insert into progress_events(id,entry_id,user_id,previous_value,current_value,unit,source,event_type,recorded_at)
      select md5('gl-carga-v1-p'||e.id)::uuid,e.id,uid,current_progress-1,current_progress,'episodes','manual','update',
        now()-((external_id::int%45)*interval '1 day')
      from lote join entries e on e.user_id=uid on conflict(id) do nothing;
    commit;`, 300_000)
  await sql('analyze users, auth_sessions, entries, progress_events, works', 60_000)
  const filas = await sql(`select i||'|'||uid||'|'||s.family_id from (${cuentasSql(usuarios)}) l
    cross join lateral (select family_id from auth_sessions where user_id=uid and revoked_at is null
      and expires_at>now()+interval '2 hours' order by expires_at desc limit 1) s order by i`)
  // Clave inventada de la copia: con ella se firman las sesiones sin pasar 400 veces por /login.
  const clave = readFileSync(new URL('compose.yml', directorio), 'utf8')
    .match(/^\s*SECRET_KEY:\s*["']?([^'"\s#]+)/m)?.[1]
  if (!clave) throw Error('Falta la clave de la copia')
  const codificar = (x) => Buffer.from(JSON.stringify(x)).toString('base64url')
  const iat = Math.floor(Date.now() / 1000) - 5
  const sesiones = [...filas.matchAll(/^\s*(\d+)\|([\da-f-]+)\|([\da-f-]+)/gm)].map(([, i, sub, sid]) => {
    const datos = codificar({ alg: 'HS256', typ: 'JWT' }) + '.' + codificar({ sub, sid, iat, exp: iat + 7200 })
    const n = Number(i) - 1
    return { i: Number(i), ip: '198.18.' + Math.floor(n / 250) + '.' + (n % 250 + 1),
      token: datos + '.' + createHmac('sha256', clave).update(datos).digest('base64url') }
  })
  if (sesiones.length !== usuarios) throw Error('Faltan sesiones')
  return sesiones
}

async function limpiar() {
  // Las entradas primero (arrastran el historial): borrar antes la cuenta recorre todo
  // progress_events una vez por usuario, porque no hay índice por user_id.
  await sql(`begin;
    create temp table lote on commit drop as select l.* from (${cuentasSql(LOTE_MAXIMO)}) l
      join users u on u.id=l.uid and u.email=l.correo;
    delete from entries where user_id in (select uid from lote);
    delete from users where id in (select uid from lote);
    delete from works w where w.external_id in
        (select (${BASE_OBRA}+j)::text from generate_series(1,${ENTRADAS}) j)
      and not exists(select from entries e where e.external_id=w.external_id);
    commit;`, 300_000)
  await sql('vacuum analyze users, entries, progress_events, works, auth_sessions', 120_000)
  const quedan = await sql(`select 'quedan='||(select count(*) from users where email like 'carga-gl-v1-%')
    ||','||(select count(*) from entries where title like 'Carga %')
    ||','||(select count(*) from works where external_id like '1900000%')`)
  const resto = quedan.match(/quedan=([\d,]+)/)?.[1]
  console.log((resto === '0,0,0' ? 'OK' : 'FALLO') + ' | limpieza | cuentas, entradas y obras que quedan: ' + resto)
  if (resto !== '0,0,0') process.exitCode = 1
}

// ── Rutas medidas ──────────────────────────────────────────────────────────────────────
const idEntrada = (i, j) => createHash('md5').update('gl-carga-v1-e' + i + '-' + j).digest('hex')
  .replace(/(.{8})(.{4})(.{4})(.{4})(.*)/, '$1-$2-$3-$4-$5')
const propia = (p) => (t) => t.startsWith('Carga ' + p.i + ' / ')
// Cada ruta devuelve {ruta, valida, cuerpo?}. `p` lleva la cuenta y los números de este turno.
const rutas = {
  ficha: (p) => {
    const id = idEntrada(p.i, p.j)
    return { ruta: '/entries/' + id, valida: (d) => d.id === id && propia(p)(d.title) }
  },
  'notas-externas': (p) => ({
    ruta: '/entries/' + idEntrada(p.i, p.j) + '/details',
    valida: (d) => d.ratings?.length > 0 && !!d.overview,
  }),
  inicio: (p) => ({
    ruta: '/home/me',
    valida: (d) => d.continuing?.length > 0 && d.continuing.every((e) => propia(p)(e.title)),
  }),
  // El AniList falso no devuelve la temporada con la forma que pide la API: «Para ti» responde
  // 503 después de autenticar y leer la biblioteca. Ese 503 concreto es el esperado.
  'para-ti': () => ({
    ruta: '/home/for-you', valida: (d) => d.status === 'ok',
    esperado503: 'No se pudieron cargar las recomendaciones de la temporada',
  }),
  'busqueda-biblioteca': (p) => {
    const texto = '/ ' + (10 + p.j % 20)
    return { ruta: '/entries/?limit=20&search=' + encodeURIComponent(texto),
      valida: (d) => d.entries?.length > 0 && d.entries.every((e) => propia(p)(e.title) && e.title.includes(texto)) }
  },
  'busqueda-catalogo': (p) => ({
    // Normal: 200 consultas que se repiten (hay caché). Lentos: cada una es nueva.
    ruta: '/external/search?q=' + (p.lento ? 'Obra-' + p.n + '-' + p.tanda : 'Obra-' + (p.n % 200)),
    valida: (d) => d.results?.length > 0,
  }),
  progreso: (p) => {
    const id = idEntrada(p.i, p.j % 100 + 1), valor = 4 + p.vuelta % 2
    return { ruta: '/entries/' + id + '/progress', cuerpo: { new_value: valor },
      valida: (d) => d.id === id && Number(d.current_progress) === valor }
  },
}
const NOMBRES = Object.keys(rutas)

function pedir(agente, cuenta, { ruta, cuerpo, valida, esperado503 }) {
  return new Promise((resolver) => {
    const plazo = AbortSignal.timeout(PLAZO)
    const fallo = (e) => resolver({ codigo: plazo.aborted ? 'plazo' : (e?.code ?? 'conexion') })
    const req = http.request({
      hostname: '127.0.0.1', port: 8890, path: '/api/v1' + ruta, agent: agente,
      method: cuerpo ? 'POST' : 'GET', signal: AbortSignal.any([freno.signal, plazo]),
      headers: { Authorization: 'Bearer ' + cuenta.token, 'X-Forwarded-For': cuenta.ip,
        ...(cuerpo && { 'Content-Type': 'application/json' }) },
    }, (res) => {
      let texto = ''
      res.setEncoding('utf8')
      res.on('data', (parte) => { texto += parte })
      res.on('error', fallo)
      res.on('end', () => {
        let valido = false
        try { valido = res.statusCode === 200 && valida(JSON.parse(texto)) } catch { /* no vale */ }
        const delFalso = res.statusCode === 503 && esperado503 && texto.includes(esperado503)
        resolver({ codigo: delFalso ? '503-falso' : String(res.statusCode), valido: valido || !!delFalso, texto })
      })
    })
    req.on('error', fallo)
    req.end(cuerpo && JSON.stringify(cuerpo))
  })
}

// ── Medidas de CPU, memoria y conexiones ───────────────────────────────────────────────
async function contenedores(muestras, sigue) {
  const aMib = { GiB: 1024, MiB: 1, KiB: 1 / 1024, B: 1 / MIB / MIB }
  while (sigue()) {
    const { stdout } = await copia(['medir'])
    for (const [, nombre, cpu, mem, unidad] of
      stdout.matchAll(/^glyphlog-auditoria-(\w+)-1\s+([\d.]+)%\s+([\d.]+)([KMG]iB|B)/gm))
      (muestras[nombre] ??= []).push({ cpu: Number(cpu), mib: Number(mem) * aMib[unidad] })
    await dormir(500)
  }
}

// Una sola consulta que muestrea pg_stat_activity cada 200 ms durante el escalón.
async function conexiones(duracion) {
  const { stderr } = await copia(['sql', `do $$
    declare n int := 0; llenas int := 0; abiertas int := 0; ocupadas int := 0; en_tx int := 0;
      esperando int := 0; suma bigint := 0; a int; o int; t int; e int;
      fin timestamptz := clock_timestamp() + interval '${duracion} seconds';
    begin while clock_timestamp() < fin loop
      perform pg_stat_clear_snapshot();
      select count(*), count(*) filter (where state<>'idle'),
        count(*) filter (where state='idle in transaction'),
        count(*) filter (where state='active' and wait_event_type in ('Lock','LWLock'))
        into a,o,t,e from pg_stat_activity
        where datname=current_database() and pid<>pg_backend_pid() and backend_type='client backend';
      n:=n+1; suma:=suma+o; abiertas:=greatest(abiertas,a); ocupadas:=greatest(ocupadas,o);
      en_tx:=greatest(en_tx,t); esperando:=greatest(esperando,e);
      if o>=${POOL} then llenas:=llenas+1; end if;
      commit; perform pg_sleep(0.2);
    end loop;
    raise notice 'POOL % % % % % % %', n, abiertas, ocupadas, en_tx, esperando, llenas,
      round(suma::numeric/greatest(n,1),1);
    end $$`], (duracion + 60) * 1000)
  const [n, abiertas, ocupadas, enTx, esperando, llenas, media] =
    stderr.match(/POOL ([\d. ]+)/)[1].trim().split(/\s+/).map(Number)
  return { n, abiertas, ocupadas, enTx, esperando, llenas, media }
}

// Contadores de red de la API y de nginx, leídos de /proc. Solo procesos de la red de la copia
// (172.29.x); producción usa otra y no se mira.
function procesoDeLaCopia(patron) {
  for (const pid of readdirSync('/proc').filter((d) => /^\d+$/.test(d))) {
    try {
      if (patron.test(readFileSync(`/proc/${pid}/cmdline`, 'utf8')) &&
        readFileSync(`/proc/${pid}/net/fib_trie`, 'utf8').includes('172.29.')) return pid
    } catch { /* el proceso ya no está o no se deja leer */ }
  }
}
function red(pid) {
  const sockets = readFileSync(`/proc/${pid}/net/sockstat`, 'utf8').match(/TCP: inuse (\d+) .*? tw (\d+)/)
  const [claves, valores] = readFileSync(`/proc/${pid}/net/netstat`, 'utf8').split('\n')
    .filter((l) => l.startsWith('TcpExt:')).map((l) => l.split(' '))
  return { abiertos: Number(sockets[1]), enEspera: Number(sockets[2]),
    desbordes: Number(valores[claves.indexOf('ListenOverflows')]) }
}
const limiteFicheros = (pid) => readFileSync(`/proc/${pid}/limits`, 'utf8').match(/Max open files\s+(\d+)/)[1]
async function redes(muestras, sigue) {
  const api = procesoDeLaCopia(/^glyphlog-api-rust/), web = procesoDeLaCopia(/^nginx: master/)
  if (!api || !web) return
  muestras.limite = limiteFicheros(api)
  while (sigue()) {
    muestras.api.push(red(api))
    muestras.web.push(red(web))
    await dormir(250)
  }
}

// ── Un escalón ─────────────────────────────────────────────────────────────────────────
const percentil = (ordenados, p) => ordenados[Math.ceil(ordenados.length * p) - 1]
const ms = (v) => (v === undefined ? '—' : v.toFixed(0))
let turno = 0

async function escalon(sesiones, clientes, lento) {
  const tanda = Date.now().toString(36)
  const agente = new http.Agent({ keepAlive: true, maxSockets: clientes, maxTotalSockets: clientes })
  const filas = Object.fromEntries(NOMBRES.map((n) => [n, []]))
  const stats = {}
  let emitiendo = true
  const antes = (await control()).cuentas
  const apiAntes = (await registros()).api
  const desdeSalud = vigilancia.salud.length
  const bucle = monitorEventLoopDelay({ resolution: 10 })
  const cpuGenerador = process.cpuUsage()
  bucle.enable()
  const inicio = performance.now(), limite = inicio + segundos * 1000
  const medidas = contenedores(stats, () => emitiendo)
  const tcp = { api: [], web: [] }
  const contadores = redes(tcp, () => emitiendo)
  const pool = conexiones(segundos)
  // Cada petición va a la ruta y la cuenta siguientes: así los límites por cuenta se
  // reparten entre todas y no se miden ellos en lugar de las rutas.
  await Promise.all(Array.from({ length: clientes }, async () => {
    // Arranque repartido en 3 s: mil conexiones en el mismo milisegundo no son usuarios.
    await dormir(Math.random() * 3000)
    while (!freno.signal.aborted && performance.now() < limite) {
      const s = turno++
      const nombre = NOMBRES[s % NOMBRES.length]
      const vuelta = Math.floor(s / NOMBRES.length)
      const cuenta = sesiones[vuelta % sesiones.length]
      // 7919 es primo: recorre las 300 entradas sin ir en fila.
      const peticion = rutas[nombre]({ i: cuenta.i, j: (vuelta * 7919) % ENTRADAS + 1,
        n: vuelta, vuelta, tanda, lento })
      const t = performance.now()
      const r = await pedir(agente, cuenta, peticion)
      if (freno.signal.aborted) break
      filas[nombre].push({ ms: performance.now() - t, codigo: r.codigo, valido: r.valido })
      if (pausa && performance.now() < limite)
        await dormir(Math.min(limite - performance.now(), pausa * (500 + 1500 * Math.random())))
    }
  }))
  const duracion = (performance.now() - inicio) / 1000
  emitiendo = false
  agente.destroy()
  bucle.disable()
  const cpu = process.cpuUsage(cpuGenerador)
  const [, bd] = await Promise.all([medidas, pool, contadores])
  const despues = (await control()).cuentas
  const salud = vigilancia.salud.slice(desdeSalud)
  const titulo = clientes + ' clientes, proveedores ' + (lento ? 'lentos (8 s)' : 'normales (150 ms)')
  console.log('\n### ' + titulo + '\n')
  console.log('| Ruta | Peticiones | p50 ms | p95 ms | máx ms | 2xx | de ellas sin datos | 429 | otros 4xx | 5xx | 503 del falso | sin respuesta |')
  console.log('|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|')
  const todas = Object.values(filas).flat()
  for (const [nombre, f] of [...Object.entries(filas), ['**Total**', todas]]) {
    // El 429 es el límite haciendo su trabajo: no entra en la latencia de la ruta.
    const t = f.filter((x) => x.codigo !== '429').map((x) => x.ms).sort((a, b) => a - b)
    const c = (filtro) => f.filter(filtro).length
    console.log('| ' + [nombre, f.length, ms(percentil(t, 0.5)), ms(percentil(t, 0.95)), ms(t.at(-1)),
      c((x) => /^2/.test(x.codigo)), c((x) => x.codigo === '200' && !x.valido),
      c((x) => x.codigo === '429'), c((x) => /^4(?!29)\d\d$/.test(x.codigo)),
      c((x) => /^5\d\d$/.test(x.codigo)), c((x) => x.codigo === '503-falso'),
      c((x) => !/^\d{3}/.test(x.codigo))].join(' | ') + ' |')
  }
  const raros = Object.entries(Object.groupBy(todas.filter((x) => x.codigo !== '200'), (x) => x.codigo))
    .map(([k, v]) => k + '=' + v.length).join(', ')
  console.log('\n- ' + (todas.length / duracion).toFixed(0) + ' respuestas/s durante ' + duracion.toFixed(1) +
    ' s (con el drenaje). Respuestas que no son 200: ' + (raros || 'ninguna') + '.')
  for (const [nombre, m] of Object.entries(stats)) {
    if (nombre === 'proveedores') continue
    console.log('- ' + nombre + ': CPU media ' + (m.reduce((s, x) => s + x.cpu, 0) / m.length).toFixed(0) +
      ' %, máx. ' + Math.max(...m.map((x) => x.cpu)).toFixed(0) + ' % (100 % = 1 hilo); memoria máx. ' +
      Math.max(...m.map((x) => x.mib)).toFixed(0) + ' MiB; ' + m.length + ' muestras.')
  }
  console.log('- Conexiones de la API (' + bd.n + ' muestras cada 200 ms): abiertas máx. ' + bd.abiertas +
    ', ocupadas media ' + bd.media + ' y máx. ' + bd.ocupadas + ', «idle in transaction» máx. ' + bd.enTx +
    ', esperando bloqueo máx. ' + bd.esperando + ', con las ' + POOL + ' ocupadas el ' +
    (100 * bd.llenas / bd.n).toFixed(0) + ' % del tiempo.')
  if (tcp.api.length) {
    const maximo = (l, campo) => Math.max(...l.map((x) => x[campo]))
    console.log('- Red (' + tcp.api.length + ' muestras): API con ' + maximo(tcp.api, 'abiertos') +
      ' sockets TCP como máximo (límite de ficheros ' + tcp.limite + ') y ' +
      (tcp.api.at(-1).desbordes - tcp.api[0].desbordes) + ' desbordes de su cola de entrada; nginx con ' +
      maximo(tcp.web, 'enEspera') + ' conexiones en TIME_WAIT como máximo.')
  }
  console.log('- Llamadas a proveedores: ' + (Object.entries(despues).map(([k, v]) => [k, v - (antes[k] ?? 0)])
    .filter(([, v]) => v).map(([k, v]) => k + '=' + v).join(', ') || 'ninguna') + '.')
  console.log('- Producción /health: ' + salud.length + ' consultas, ' + salud.filter((s) => !s.bien).length +
    ' fallidas, máx. ' + ms(Math.max(...salud.map((s) => s.ms))) + ' ms. Memoria disponible mínima: ' +
    Math.min(...vigilancia.libre.slice(desdeSalud)).toFixed(2) + ' GiB.')
  console.log('- Generador: CPU ' + ((cpu.user + cpu.system) / 1e4 / duracion).toFixed(0) +
    ' %, retraso del bucle p99 ' + (bucle.percentile(99) / 1e6).toFixed(0) + ' ms.')
  await errores(inicio, apiAntes)
  const validas = todas.filter((x) => x.valido).length
  const limitadas = todas.filter((x) => x.codigo === '429').length
  const caidas = todas.filter((x) => !/^\d{3}/.test(x.codigo) || /^5\d\d$/.test(x.codigo)).length
  // Con proveedores lentos, una búsqueda vacía es la degradación prevista, no un fallo.
  const bien = todas.length > 0 && caidas === 0 && (lento || validas + limitadas === todas.length)
  if (!bien) process.exitCode = 1
  console.log('\n' + (bien ? 'OK' : 'FALLO') + ' | ' + titulo + ' | ' + validas + '/' + todas.length +
    ' válidas, ' + limitadas + ' con 429, ' + caidas + ' 5xx o sin respuesta')
}

// Errores que han dejado la API y nginx en sus registros. La API no fecha sus líneas, así que
// se cuentan antes y después; nginx sí, y se filtra por hora (el contenedor va en UTC).
async function registros(desde = Infinity) {
  const { stdout } = await copia(['logs', '100000'])
  const api = {}, nginx = {}
  for (const linea of stdout.split('\n')) {
    if (linea.startsWith('api-1')) {
      const texto = linea.replace(/^api-1\s*\|\s*/, '').replace(/[\da-f]{8}-[\da-f-]{27}/g, '<id>').slice(0, 160)
      if (texto) api[texto] = (api[texto] ?? 0) + 1
      continue
    }
    const e = linea.match(/(\d{4})\/(\d\d)\/(\d\d) (\d\d:\d\d:\d\d) \[(warn|error|crit|alert|emerg)\] [^:]*: (?:\*\d+ )?([^,]+)/)
    if (e && Date.parse(`${e[1]}-${e[2]}-${e[3]}T${e[4]}Z`) >= desde - 1000) {
      const clave = '[' + e[5] + '] ' + e[6]
      nginx[clave] = (nginx[clave] ?? 0) + 1
    }
  }
  return { api, nginx }
}
async function errores(inicio, apiAntes) {
  const { api, nginx } = await registros(Date.now() - (performance.now() - inicio))
  const nuevos = Object.fromEntries(Object.entries(api)
    .map(([k, v]) => [k, v - (apiAntes[k] ?? 0)]).filter(([, v]) => v > 0))
  const texto = (o) => Object.entries(o).sort((a, b) => b[1] - a[1]).slice(0, 6)
    .map(([k, v]) => v + '× ' + k).join('; ') || 'nada'
  console.log('- Avisos de nginx en el escalón: ' + texto(nginx) + '.')
  console.log('- Líneas nuevas en el registro de la API: ' + texto(nuevos) + '.')
}

// El token de Twitch se pide con un cerrojo cogido. Si no hay uno guardado (arranque, caducidad,
// Twitch caído), las búsquedas de juegos hacen fila: la n-ésima espera n veces.
async function filaDeTwitch(sesiones) {
  await control('/modo', { twitch: { espera: 2000 }, igdb: { espera: 0 } })
  const agente = new http.Agent()
  const tiempos = await Promise.all(sesiones.slice(0, 5).map(async (cuenta, k) => {
    const t = performance.now()
    const r = await pedir(agente, cuenta,
      { ruta: '/external/search?type=game&q=Fila-' + Date.now().toString(36) + k, valida: () => true })
    return { s: (performance.now() - t) / 1000, codigo: r.codigo }
  }))
  agente.destroy()
  const orden = tiempos.sort((a, b) => a.s - b.s)
  const enFila = orden.at(-1).s > 3 * orden[0].s
  console.log((enFila ? 'FALLO' : 'OK') + ' | búsquedas de juegos en fila por el token | 5 a la vez, ' +
    orden.map((x) => x.codigo + ' en ' + x.s.toFixed(1) + ' s').join(', '))
  if (enFila) process.exitCode = 1
}

// ── Ejecución ──────────────────────────────────────────────────────────────────────────
async function ejecutar() {
  const previo = (await control()).modo
  // Antes de sembrar: si producción ya va mal o falta memoria, no se empieza.
  if (!(await mirarSalud()).bien || memoriaLibre() < 2) throw Error('Producción o memoria no permiten empezar')
  const vigia = vigilar()
  try {
    const sesiones = await sembrar()
    console.log('OK | siembra | ' + usuarios + ' cuentas, ' + usuarios * ENTRADAS + ' entradas y otros tantos avances')
    await retrasar(150)
    // Control positivo: cada ruta responde bien a su dueño antes de cargarla.
    const agente = new http.Agent()
    let todo = true
    for (const nombre of NOMBRES) {
      const r = await pedir(agente, sesiones[0],
        rutas[nombre]({ i: sesiones[0].i, j: 7, n: 7, vuelta: 0, tanda: 'c', lento: false }))
      todo &&= !!r.valido
      console.log((r.valido ? 'OK' : 'FALLO') + ' | control ' + nombre + ' | ' + r.codigo + ', ' +
        (r.texto?.length ?? 0) + ' caracteres' + (r.valido ? '' : ' ' + r.texto?.slice(0, 200)))
    }
    agente.destroy()
    if (!todo) { process.exitCode = 1; return }
    if (args.twitch) return await filaDeTwitch(sesiones)
    if (args.control) return
    for (const lento of [false, true]) {
      if (lento && lentos.length) {
        // Las obras caducan para que la ficha tenga que volver a preguntar.
        await sql(`update works set fetched_at=now()-interval '2 days' where data->>'fixture'='gl-carga-v1'`)
        await retrasar(8000)
      }
      for (const clientes of lento ? lentos : escalones) {
        if (freno.signal.aborted) return
        await escalon(sesiones, clientes, lento)
        await dormir(10_000, null, { signal: freno.signal }).catch(() => {})
      }
    }
  } finally {
    if (freno.signal.aborted) {
      process.exitCode = 1
      console.log('FALLO | freno de seguridad | ' + freno.signal.reason)
    }
    vigilancia.activa = false
    await vigia
    // Los proveedores falsos son compartidos: se dejan como estaban.
    await control('/modo', Object.fromEntries(PROVEEDORES.map((p) => [p, previo[p] ?? {}])))
  }
}

if (args.limpiar) await limpiar()
else await ejecutar()
