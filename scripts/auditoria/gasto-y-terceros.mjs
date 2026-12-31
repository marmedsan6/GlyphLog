// Auditoría del gasto de IA y de las cuotas de terceros, solo contra la copia aislada.
//
//   node scripts/auditoria/gasto-y-terceros.mjs
//
// Crea sus propias cuentas, usa IP del rango 192.0.2.0/24, quita los modos que pone en el
// proveedor falso y borra sus filas de ai_calls al terminar (el presupuesto es global).
// «OK» = la defensa aguanta; «FALLO» = el problema se ha reproducido.
import { randomUUID, randomInt } from 'node:crypto';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

const API = 'http://127.0.0.1:8890';
const FALSO = 'http://127.0.0.1:18990/__control';
const COPIA = fileURLToPath(new URL('./copia.sh', import.meta.url));
const marca = randomUUID().slice(0, 8);
const usuarios = [];
let fallos = 0;

const prueba = (bien, nombre, detalle) => {
  if (!bien) fallos++;
  console.log(`${bien ? 'OK' : 'FALLO'} | ${nombre} | ${detalle}`);
};
const pausa = (ms) => new Promise((listo) => setTimeout(listo, ms));
const control = async (ruta = '', cuerpo) =>
  (await fetch(FALSO + ruta, cuerpo && { method: 'POST', body: JSON.stringify(cuerpo) })).json();
const llamadas = async (proveedor) => (await control()).cuentas[proveedor] ?? 0;
const sql = async (consulta) =>
  (await promisify(execFile)('bash', [COPIA, 'sql', consulta])).stdout;
// Primera celda de la primera fila de una consulta.
const valor = async (consulta) => (await sql(consulta)).split('\n')[2].trim();

async function pedir(ruta, { cuenta, cuerpo, metodo, senal } = {}) {
  const inicio = Date.now();
  const r = await fetch(API + ruta, {
    method: metodo ?? (cuerpo ? 'POST' : 'GET'),
    signal: senal ?? AbortSignal.timeout(40_000),
    headers: {
      'X-Forwarded-For': cuenta?.ip ?? `192.0.2.${randomInt(20, 250)}`,
      ...(cuenta && { Authorization: `Bearer ${cuenta.token}` }),
      ...(cuerpo && { 'Content-Type': 'application/json' }),
    },
    body: cuerpo && JSON.stringify(cuerpo),
  });
  const texto = await r.text();
  let json;
  try { json = JSON.parse(texto); } catch { /* respuesta que no es JSON */ }
  return { estado: r.status, texto, json, ms: Date.now() - inicio };
}

async function cuentaNueva() {
  for (let intento = 0; intento < 5; intento++) {
    const ip = `192.0.2.${randomInt(20, 250)}`;
    const r = await pedir('/api/v1/auth/register', {
      cuenta: undefined,
      cuerpo: { email: `aud3-${marca}-${randomUUID().slice(0, 8)}@example.com`, password: randomUUID() },
    });
    if (r.estado === 201) {
      usuarios.push(r.json.user.id);
      return { id: r.json.user.id, token: r.json.access_token, ip };
    }
  }
  throw new Error('no se pudo registrar una cuenta');
}

// Gasto inventado a nombre de una cuenta, para acercarse a un tope sin hacer cientos de llamadas.
const rellenar = (cuenta, usd, fecha = 'now()') =>
  sql(`INSERT INTO ai_calls (id,user_id,kind,model,input_tokens,output_tokens,cost_usd,created_at)
    SELECT gen_random_uuid(),'${cuenta.id}','import','relleno',0,0,${usd},${fecha}`);

const lista = { source: 'text', content: `Frieren - viendo - 9/10 ${marca}` };
const importar = (cuenta, cuerpo = lista, senal) =>
  pedir('/api/v1/import/parse', { cuenta, cuerpo, senal });

try {
  // ── IA ────────────────────────────────────────────────────────────────────────────────
  const a = await cuentaNueva();
  const control1 = await importar(a);
  prueba(control1.estado === 200, 'control: importar funciona para el dueño', `HTTP ${control1.estado}`);
  prueba((await pedir('/api/v1/import/parse', { cuerpo: lista })).estado === 401,
    'importar exige sesión', 'sin token');

  // Ráfaga: 40 peticiones a la vez de una cuenta.
  const b = await cuentaNueva();
  let antes = await llamadas('openai');
  const rafaga = await Promise.all(Array.from({ length: 40 }, () => importar(b)));
  const aceptadas = rafaga.filter((r) => r.estado === 200).length;
  const usos = await valor(`SELECT count(*) FROM ai_usage WHERE user_id='${b.id}'`);
  const gastos = await valor(`SELECT count(*) FROM ai_calls WHERE user_id='${b.id}'`);
  const reales = (await llamadas('openai')) - antes;
  prueba(aceptadas === 5 && reales === 5, 'ráfaga de 40 no pasa de 5 por minuto',
    `aceptadas ${aceptadas}, 429 ${rafaga.filter((r) => r.estado === 429).length}, llamadas ${reales}, ai_usage ${usos}, ai_calls ${gastos}`);

  // Una sola petición contada, muchas llamadas al modelo.
  const c = await cuentaNueva();
  antes = await llamadas('openai');
  const muchas = await importar(c, { source: 'text', content: Array.from({ length: 3000 }, (_, i) => `x${i}`).join('\n') });
  const porPeticion = (await llamadas('openai')) - antes;
  const cupo = await valor(`SELECT count(*) FROM ai_usage WHERE user_id='${c.id}'`);
  prueba(porPeticion <= 10, 'una importación no dispara llamadas sin tope',
    `HTTP ${muchas.estado}: ${porPeticion} llamadas al modelo y ${cupo} petición descontada del cupo`);

  // Amplificación: la cabecera de un export MAL se repite en cada bloque. Se corta tras la
  // primera llamada para que quede a la vista la reserva de ese bloque.
  const d = await cuentaNueva();
  const mal = { source: 'mal', content: 'h'.repeat(100_000) + '<anime></anime>\n'.repeat(600) };
  await control('/modo', { openai: { espera: 3000 } });
  antes = await llamadas('openai');
  await importar(d, mal, AbortSignal.timeout(1500)).catch(() => {});
  await pausa(4000);
  const trasCortar = (await llamadas('openai')) - antes;
  const [bytes, coste] = (await valor(
    `SELECT input_tokens || ' ' || cost_usd FROM ai_calls WHERE user_id='${d.id}' ORDER BY created_at LIMIT 1`)).split(' ');
  prueba(Number(bytes) < 20_000, 'la cabecera repetida no infla cada bloque',
    `cuerpo de ${mal.content.length} caracteres → bloques de ${bytes} bytes; reserva ${coste} USD cada uno`);
  prueba(trasCortar === 1, 'cortar la conexión detiene las llamadas y conserva la reserva',
    `${trasCortar} llamada, ${coste} USD anotados`);

  // Cancelar con texto de 4 bytes por carácter: queda anotado el máximo, un token por byte.
  const g = await cuentaNueva();
  await control('/modo', { openai: { espera: 3000 } });
  await importar(g, { source: 'text', content: '😀'.repeat(120_000) }, AbortSignal.timeout(1500)).catch(() => {});
  await pausa(500);
  const anotado = Number(await valor(`SELECT coalesce(sum(cost_usd),0) FROM ai_calls WHERE user_id='${g.id}'`));
  prueba(anotado * 30 < 15, 'una cuenta no agota el mes cancelando sus 30 peticiones del día',
    `1 petición cancelada anota ${anotado.toFixed(4)} USD; ${Math.ceil(15 / anotado)} agotan los 15 del mes`);
  await control('/modo', { openai: {} });

  // Errores del modelo: 400 (no se factura) y 500/429 (Retry-After: 60).
  for (const estado of [400, 429, 500]) {
    const u = await cuentaNueva();
    await control('/modo', { openai: { estado } });
    antes = await llamadas('openai');
    await importar(u, lista, AbortSignal.timeout(2000)).catch(() => {});
    await pausa(300);
    const n = (await llamadas('openai')) - antes;
    const usd = Number(await valor(`SELECT coalesce(sum(cost_usd),0) FROM ai_calls WHERE user_id='${u.id}'`));
    const usado = await valor(`SELECT count(*) FROM ai_usage WHERE user_id='${u.id}'`);
    prueba(estado === 500 ? usd > 0 : usd === 0, `error ${estado} del modelo: gasto bien anotado`,
      `llamadas ${n}, anotado ${usd} USD, cupo gastado ${usado}`);
  }
  await control('/modo', { openai: {} });

  // Sin `usage` debe quedar la reserva. Necesita el proveedor falso nuevo en la copia.
  const h = await cuentaNueva();
  await control('/modo', { openai: { sinUso: true } });
  const sin = await importar(h);
  const [entrada, usdSin] = (await valor(
    `SELECT input_tokens || ' ' || cost_usd FROM ai_calls WHERE user_id='${h.id}'`)).split(' ');
  if (sin.json?.entries?.length === 0 && entrada === '100') {
    console.log('OMITIDO | respuesta sin usage | hay que reiniciar el proveedor falso de la copia');
  } else {
    prueba(Number(usdSin) > 0.02, 'respuesta sin usage: se conserva la reserva', `${usdSin} USD anotados`);
  }
  await control('/modo', { openai: {} });

  // Tope mensual con peticiones simultáneas: se deja sitio para dos reservas y entran ocho.
  // El relleno lleva fecha del día 1 para que no cuente en el tope diario.
  const inicioMes = `date_trunc('month', now(), 'Europe/Madrid')`;
  if ((await valor(`SELECT now() - ${inicioMes} > interval '25 hours'`)) !== 't') {
    console.log('OMITIDO | el tope mensual no se salta en paralelo | es día 1: el relleno contaría en el tope diario');
  } else {
    const e = await cuentaNueva();
    const otros = await Promise.all(Array.from({ length: 8 }, () => cuentaNueva()));
    await control('/modo', { openai: { espera: 2000 } });
    await rellenar(e, `15 - 0.055 - (SELECT coalesce(sum(cost_usd),0) FROM ai_calls
      WHERE created_at >= ${inicioMes})`, inicioMes);
    antes = await llamadas('openai');
    const tope = await Promise.all(otros.map((u) => importar(u)));
    const pasan = (await llamadas('openai')) - antes;
    const total = Number(await valor(`SELECT sum(cost_usd) FROM ai_calls WHERE created_at >= ${inicioMes}`));
    const pausadas = tope.filter((r) => r.estado === 503).length;
    prueba(pasan === 2 && pausadas === 6 && total <= 15, 'el tope mensual no se salta en paralelo',
      `pasan ${pasan} de 8, pausadas ${pausadas}, gasto del mes ${total.toFixed(4)} USD`);
    await sql(`DELETE FROM ai_calls WHERE user_id='${e.id}'`);
    await control('/modo', { openai: {} });
  }

  // Topes de 24 horas (GLYPHAI_DAILY_BUDGET=2 y GLYPHAI_USER_DAILY_BUDGET=1).
  const propio = await cuentaNueva();
  const vecino = await cuentaNueva();
  await rellenar(propio, '0.99');
  antes = await llamadas('openai');
  const agotado = await importar(propio);
  const tras = (await llamadas('openai')) - antes;
  const ajeno = await importar(vecino);
  prueba(agotado.estado === 429 && /tope de gasto diario/.test(agotado.texto) && tras === 0 && ajeno.estado === 200,
    'tope diario por usuario: 1 USD, sin afectar al resto',
    `quien lo agotó → ${agotado.estado} y ${tras} llamadas; otra cuenta → ${ajeno.estado}`);
  await sql(`DELETE FROM ai_calls WHERE user_id='${propio.id}'`);

  const relleno = await cuentaNueva();
  const varios = await Promise.all(Array.from({ length: 8 }, () => cuentaNueva()));
  await control('/modo', { openai: { espera: 2000 } });
  await rellenar(relleno, `2 - 0.055 - (SELECT coalesce(sum(cost_usd),0) FROM ai_calls
    WHERE created_at > now() - interval '24 hours')`);
  antes = await llamadas('openai');
  const delDia = await Promise.all(varios.map((u) => importar(u)));
  const entran = (await llamadas('openai')) - antes;
  const gastoDia = Number(await valor(
    `SELECT sum(cost_usd) FROM ai_calls WHERE created_at > now() - interval '24 hours'`));
  const conTope = delDia.filter((r) => r.estado === 429 && /tope de gasto diario/.test(r.texto)).length;
  prueba(entran === 2 && conTope === 6 && gastoDia <= 2, 'tope diario de la aplicación: 2 USD, también en paralelo',
    `pasan ${entran} de 8, con 429 ${conTope}, gasto en 24 h ${gastoDia.toFixed(4)} USD`);
  await sql(`DELETE FROM ai_calls WHERE user_id='${relleno.id}'`);
  await control('/modo', { openai: {} });

  // Borrar la cuenta no debe devolver presupuesto.
  const fk = await valor(`SELECT confdeltype FROM pg_constraint WHERE conname='ai_calls_user_id_fkey'`);
  prueba(fk === 'n', 'borrar la cuenta no borra el gasto', `ai_calls.user_id ON DELETE ${fk === 'n' ? 'SET NULL' : fk}`);

  // ── Terceros ──────────────────────────────────────────────────────────────────────────
  // La búsqueda admite 30 por minuto y usuario: cada prueba usa su propia cuenta.
  const buscador = async () => {
    const cuenta = await cuentaNueva();
    const buscar = (q, senal) =>
      pedir(`/api/v1/external/search?q=${encodeURIComponent(q)}&type=anime`, { cuenta, senal });
    return Object.assign(buscar, { cuenta });
  };
  prueba((await pedir('/api/v1/external/search?q=naruto')).estado === 401, 'buscar exige sesión', 'sin token');

  const limitado = await buscador();
  antes = await llamadas('anilist');
  const distintas = [];
  for (let i = 0; i < 31; i++) distintas.push(await limitado(`obra ${marca} ${i}`));
  const nDistintas = (await llamadas('anilist')) - antes;
  const admitidas = distintas.slice(0, 30).filter((r) => r.estado === 200).length;
  prueba(admitidas === 30 && distintas[30].estado === 429 && nDistintas === 30,
    'búsquedas: 30 por minuto y usuario',
    `${admitidas} de las 30 primeras aceptadas, la 31.ª → ${distintas[30].estado}, ${nDistintas} llamadas a AniList`);

  const repetidor = await buscador();
  antes = await llamadas('anilist');
  const repetidas = [];
  for (let i = 0; i < 30; i++) repetidas.push(await repetidor(`igual ${marca}`));
  const nIguales = (await llamadas('anilist')) - antes;
  prueba(nIguales === 1 && repetidas.every((r) => r.estado === 200), 'la caché evita repetir la misma búsqueda',
    `30 iguales: ${nIguales} llamadas`);

  const simultaneo = await buscador();
  await control('/modo', { anilist: { espera: 1000 } });
  antes = await llamadas('anilist');
  const aLaVez = await Promise.all(Array.from({ length: 20 }, () => simultaneo(`a la vez ${marca}`)));
  const nParalelas = (await llamadas('anilist')) - antes;
  prueba(nParalelas === 1, 'peticiones iguales simultáneas comparten una llamada',
    `20 a la vez con la caché vacía: ${nParalelas} llamadas, estados ${[...new Set(aLaVez.map((r) => r.estado))]}`);
  await control('/modo', { anilist: {} });

  // 429 del proveedor con Retry-After: 60 y el pool de 15 conexiones.
  const saturado = await buscador();
  const sano = await pedir('/api/v1/users/me', { cuenta: saturado.cuenta });
  await control('/modo', { anilist: { estado: 429 } });
  const cortar = new AbortController();
  const colgadas = Array.from({ length: 16 }, (_, i) =>
    saturado(`pool${marca}${i}`, cortar.signal).catch(() => {}));
  await pausa(2000);
  const ocupadas = await valor(
    `SELECT count(*) FROM pg_stat_activity WHERE datname='glyphlog' AND state='idle in transaction'`);
  const victima = await pedir('/api/v1/users/me', { cuenta: a, senal: AbortSignal.timeout(6000) })
    .catch(() => ({ estado: 'sin respuesta', ms: 6000 }));
  cortar.abort();
  await Promise.all(colgadas);
  await control('/modo', { anilist: {} });
  // Tras un 429 sin Retry-After la API no pregunta a AniList en un minuto.
  await pausa(61_000);
  prueba(victima.estado === 200 && victima.ms < 2000, 'un proveedor saturado no bloquea al resto',
    `antes ${sano.ms} ms; con 16 búsquedas: ${ocupadas} conexiones retenidas, /users/me de otra cuenta → ${victima.estado} en ${victima.ms} ms`);

  // Qué ve el usuario y cuánto se insiste si AniList falla o no contesta.
  // Con 500 el falso manda Retry-After: 60; se mira si a los 3 s sigue sin contestar.
  await control('/modo', { anilist: { estado: 500 } });
  antes = await llamadas('anilist');
  const paciente = await buscador();
  const roto = await paciente(`roto${marca}`, AbortSignal.timeout(3000)).catch(() => ({ estado: 'sin respuesta', ms: 3000 }));
  prueba(roto.ms < 3000, 'AniList con 500 y Retry-After: la búsqueda no espera lo que diga el proveedor',
    `${roto.estado} a los ${roto.ms} ms, ${(await llamadas('anilist')) - antes} intento(s) al proveedor`);
  await control('/modo', { anilist: { espera: 20_000 } });
  antes = await llamadas('anilist');
  const lento = await paciente(`lento ${marca}`);
  prueba(lento.ms < 8000, 'AniList tarda 20 s: la búsqueda responde pronto',
    `HTTP ${lento.estado} ${lento.texto} en ${lento.ms} ms tras ${(await llamadas('anilist')) - antes} intentos`);
  await control('/modo', { anilist: {} });

  // Descubrir es público: veinte visitas anónimas a la vez.
  antes = await llamadas('anilist');
  const visitas = await Promise.all(Array.from({ length: 20 }, () => pedir('/api/v1/discover/manga')));
  const nPublicas = (await llamadas('anilist')) - antes;
  prueba(nPublicas <= 1, 'descubrir manga sin sesión usa la caché',
    `estados ${[...new Set(visitas.map((r) => r.estado))]}, ${nPublicas} llamadas`);

  // Importar el resultado: se guarda al momento y el catálogo se consulta después, en serie y
  // una cada tres segundos entre todas las cuentas (AniList, degradada, admite 30 por minuto).
  // Se importa poco para que no quede cola al terminar.
  const importadores = [await cuentaNueva(), await cuentaNueva()];
  const porCuenta = 20;
  antes = await llamadas('anilist');
  const ejecutadas = await Promise.all(importadores.map((cuenta, n) => pedir('/api/v1/import/execute', {
    cuenta,
    cuerpo: { entries: Array.from({ length: porCuenta }, (_, i) => ({
      title: `importada ${marca} ${n} ${i}`, type: 'anime', status: 'completed', confidence: 1,
    })) },
  })));
  const ejecutada = ejecutadas[0];
  prueba(ejecutadas.every((r) => r.estado === 200 && r.json?.created === porCuenta && r.ms < 8000),
    'importar guarda las entradas sin esperar al catálogo',
    ejecutadas.map((r) => `HTTP ${r.estado}, ${r.json?.created} creadas en ${r.ms} ms`).join(' · '));
  await pausa(10_000);
  const en10s = (await llamadas('anilist')) - antes;
  prueba(en10s >= 1 && en10s <= 5, 'dos importaciones a la vez no pasan de 30 consultas por minuto a AniList',
    `${en10s} llamadas en unos 10 s para ${porCuenta * 2} entradas (tope 5)`);
  const ids = importadores.map((cuenta) => `'${cuenta.id}'`);
  const completas = async () => Number(await valor(
    `SELECT count(*) FROM entries WHERE user_id IN (${ids}) AND genres IS NOT NULL`));
  for (let i = 0; i < 90 && (await completas()) < porCuenta * 2; i++) await pausa(2000);
  const completadas = await completas();
  const nImport = (await llamadas('anilist')) - antes;
  prueba(completadas === porCuenta * 2 && nImport === porCuenta * 2, 'la importación se completa en segundo plano',
    `${completadas} de ${porCuenta * 2} con géneros tras ${nImport} llamadas`);

  // YouTube: unidades de la API que gasta un análisis (search = 100, channels = 1).
  const y = await cuentaNueva();
  const analizar = (vuelta) => pedir('/api/v1/discover/youtube/analyze', {
    cuenta: y,
    cuerpo: { channel_urls: [0, 1, 2, 3, 4].map((i) => `https://www.youtube.com/@noexiste${marca}${vuelta}${i}`) },
  });
  antes = await llamadas('youtube');
  const yt = await analizar(0);
  const nYt = (await llamadas('youtube')) - antes;
  prueba(nYt === 5, 'un handle que no existe no gasta una búsqueda de 100 unidades',
    `HTTP ${yt.estado}: ${nYt} llamadas para 5 handles`);
  const siguientes = [];
  for (let vuelta = 1; vuelta < 5; vuelta++) siguientes.push((await analizar(vuelta)).estado);
  antes = await llamadas('youtube');
  const sexto = await analizar(5);
  const nSexto = (await llamadas('youtube')) - antes;
  prueba(!siguientes.includes(429) && sexto.estado === 429 && /análisis de YouTube/.test(sexto.texto) && nSexto === 0,
    'YouTube: 5 análisis al día por usuario',
    `del 2.º al 5.º ${siguientes}; el 6.º → ${sexto.estado} con ${nSexto} llamadas`);

  // Imágenes: sin firma no se llega a Trakt, y las claves no salen en ninguna respuesta.
  antes = await llamadas('trakt-img');
  const sinFirma = await Promise.all([
    '/api/v1/external/images/movies/1/00000000000000000000000000000000/poster.webp',
    '/api/v1/external/images/movies/1/x/http%3A%2F%2F127.0.0.1',
    '/api/v1/external/images/..%2F..%2Fadmin/1/x/poster.webp',
  ].map((ruta) => pedir(ruta)));
  prueba(sinFirma.every((r) => r.estado === 404) && (await llamadas('trakt-img')) === antes,
    '/external/images no sirve como proxy (SSRF)', `estados ${sinFirma.map((r) => r.estado)}`);

  const textos = [yt, ejecutada, muchas, victima, ...distintas].map((r) => r.texto ?? '').join();
  const html = await pedir('/');
  let js = '';
  for (const [, ruta] of html.texto.matchAll(/(?:src|href)="(\/assets\/[\w.-]+\.js)"/g)) js += (await pedir(ruta)).texto;
  const claves = /inventada|clave-inventada|IGDB_CLIENT_SECRET|YOUTUBE_API_KEY=|OPENAI_API_KEY=/;
  prueba(js.length > 1000 && !claves.test(textos + js), 'las claves no salen en respuestas ni en el JavaScript',
    `${js.length} caracteres de JS revisados`);
} catch (error) {
  prueba(false, 'el script terminó antes de tiempo', error.message);
} finally {
  await control('/modo', { openai: {}, anilist: {} });
  if (usuarios.length) {
    await sql(`DELETE FROM ai_calls WHERE user_id IN (${usuarios.map((id) => `'${id}'`)})`);
  }
}
process.exit(fallos ? 1 : 0);
