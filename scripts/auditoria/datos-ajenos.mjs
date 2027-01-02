// Auditoría de autorización entre cuentas (etapa 7): ¿puede la cuenta B leer,
// cambiar, borrar o deducir algo de la cuenta A? Solo contra la copia aislada.
//
//   node scripts/auditoria/datos-ajenos.mjs
//
// Crea sus propias cuentas en cada ejecución. Sale con 1 si hay algún FALLO.
import { execFileSync, spawnSync } from 'node:child_process';
import { createHmac, randomBytes, randomInt, randomUUID } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';

const BASE = 'http://127.0.0.1:8890'; // fijo a propósito: nunca producción
const API = `${BASE}/api/v1`;
const AQUI = dirname(fileURLToPath(import.meta.url));
const RAIZ = join(AQUI, '../..');
const RUN = randomBytes(4).toString('hex');
const PASS = `Clave-${RUN}-larga-1!`;
const SECRETO = `SECRETO-A-${RUN}`;

let fallos = 0;
let total = 0;
function prueba(nombre, ok, detalle = '') {
  total++;
  if (!ok) fallos++;
  console.log(`${ok ? 'OK' : 'FALLO'} | ${nombre} | ${detalle}`);
}
const nota = (nombre, detalle) => console.log(`NOTA | ${nombre} | ${detalle}`);

// ---------- Clasificación de TODAS las operaciones del contrato ----------
// clase:  publica (a propósito) · sesion (actúa sobre quien llama) · recurso (lleva id de algo con dueño)
// acceso: nadie = sin credencial · web = solo JWT · asistente = JWT y token de asistente
//         todos = además el token de la extensión · dispositivo = solo un token de dispositivo
const C = {};
const clasifica = (clase, acceso, ...ops) => ops.forEach((o) => { C[o] = { clase, acceso }; });
clasifica('publica', 'nadie',
  'GET /health', 'POST /api/v1/auth/register', 'POST /api/v1/auth/login', 'POST /api/v1/auth/google',
  'POST /api/v1/auth/recover/request', 'POST /api/v1/auth/recover/link', 'POST /api/v1/auth/email/confirm',
  'POST /api/v1/auth/refresh', 'POST /api/v1/auth/logout',
  'POST /api/v1/devices/activate', 'GET /api/v1/external/images/{group}/{id}/{signature}/{file}',
  'GET /api/v1/discover/anime-season', 'GET /api/v1/discover/games', 'GET /api/v1/discover/manga',
  'GET /api/v1/discover/releases');
clasifica('sesion', 'web',
  'POST /api/v1/ai/chat', 'GET /api/v1/ai/conversations', 'POST /api/v1/ai/recommendations', 'POST /api/v1/ai/youtube',
  'GET /api/v1/auth/sessions', 'GET /api/v1/devices/', 'POST /api/v1/devices/assistant', 'POST /api/v1/devices/pair',
  'POST /api/v1/discover/youtube/analyze', 'POST /api/v1/import/execute', 'POST /api/v1/import/parse',
  'GET /api/v1/integrations/simkl', 'DELETE /api/v1/integrations/simkl', 'PATCH /api/v1/integrations/simkl',
  'POST /api/v1/integrations/simkl/authorize', 'POST /api/v1/integrations/simkl/callback',
  'POST /api/v1/integrations/simkl/import', 'POST /api/v1/integrations/simkl/preview',
  'POST /api/v1/recommendations/generate', 'DELETE /api/v1/users/me', 'PATCH /api/v1/users/me',
  'POST /api/v1/users/me/avatar', 'DELETE /api/v1/users/me/avatar', 'GET /api/v1/users/me/export',
  'PUT /api/v1/users/me/password', 'POST /api/v1/users/me/email/confirmation',
  'POST /api/v1/users/me/google', 'DELETE /api/v1/users/me/google',
  // El buzón es de una sola cuenta: a cualquier otra le contesta 403 (http_feedback_tests.rs).
  'POST /api/v1/feedback', 'GET /api/v1/inbox', 'GET /api/v1/inbox/{message_id}/screenshot',
  'POST /api/v1/inbox/{message_id}/done');
clasifica('sesion', 'asistente', 'GET /api/v1/users/me');
clasifica('sesion', 'dispositivo', 'POST /api/v1/devices/unpair');
clasifica('sesion', 'todos',
  'GET /api/v1/entries/', 'POST /api/v1/entries/', 'GET /api/v1/external/games/playtime', 'GET /api/v1/external/search',
  'GET /api/v1/home/for-you', 'GET /api/v1/home/me', 'GET /api/v1/stats/overview');
clasifica('recurso', 'web',
  'GET /api/v1/ai/conversations/{conversation_id}', 'DELETE /api/v1/ai/conversations/{conversation_id}',
  'POST /api/v1/ai/conversations/{conversation_id}/proposals/{proposal_id}/discard',
  'POST /api/v1/ai/conversations/{conversation_id}/proposals/{proposal_id}/save',
  'DELETE /api/v1/auth/sessions/{session_id}', 'DELETE /api/v1/devices/{device_id}',
  'PUT /api/v1/entries/{entry_id}/catalog-link', 'POST /api/v1/entries/{entry_id}/cover',
  'GET /api/v1/entries/{entry_id}/details', 'GET /api/v1/entries/{entry_id}/progress/history',
  'POST /api/v1/entries/{entry_id}/progress/reset');
clasifica('recurso', 'asistente', 'PUT /api/v1/entries/{entry_id}', 'DELETE /api/v1/entries/{entry_id}');
clasifica('recurso', 'todos', 'GET /api/v1/entries/{entry_id}', 'POST /api/v1/entries/{entry_id}/progress');

const contrato = JSON.parse(readFileSync(join(RAIZ, 'apps/web/openapi.json'), 'utf8'));
const operaciones = Object.entries(contrato.paths).flatMap(([ruta, metodos]) =>
  Object.entries(metodos).map(([m, op]) => ({ clave: `${m.toUpperCase()} ${ruta}`, metodo: m.toUpperCase(), ruta, op })));
const sinClasificar = operaciones.filter((o) => !C[o.clave]).map((o) => o.clave);
const sobrantes = Object.keys(C).filter((k) => !operaciones.some((o) => o.clave === k));
prueba('contrato: todas las operaciones clasificadas', !sinClasificar.length && !sobrantes.length,
  `${operaciones.length} operaciones; sin clasificar=[${sinClasificar}] sobrantes=[${sobrantes}]`);
const incoherentes = operaciones.filter((o) => C[o.clave] && !!(o.op.security ?? contrato.security)?.length !== (C[o.clave].acceso !== 'nadie'));
prueba('contrato: "security" coincide con la clasificación', !incoherentes.length, `[${incoherentes.map((o) => o.clave)}]`);

// ---------- Utilidades HTTP ----------
const ip = () => `203.0.113.${randomInt(1, 255)}`;
async function pide(metodo, ruta, { token, json, form, cuerpo, cabeceras = {}, desde } = {}) {
  const h = { 'x-forwarded-for': desde ?? ip(), ...cabeceras };
  if (token !== undefined) h.authorization = `Bearer ${token}`;
  let body = cuerpo;
  if (json !== undefined) { h['content-type'] = 'application/json'; body = JSON.stringify(json); }
  if (form) body = form;
  const r = await fetch(ruta.startsWith('http') ? ruta : BASE + ruta, { method: metodo, headers: h, body, redirect: 'manual' });
  const bytes = Buffer.from(await r.arrayBuffer());
  let datos;
  try { datos = JSON.parse(bytes.toString()); } catch { datos = undefined; }
  return { s: r.status, datos, texto: bytes.toString(), bytes, h: r.headers };
}
function formulario(campos) {
  const f = new FormData();
  for (const [k, v] of Object.entries(campos)) {
    if (v && v.bytes) f.append(k, new Blob([v.bytes], { type: 'image/png' }), 'x.png');
    else f.append(k, String(v));
  }
  return f;
}
function png(rojo) {
  const trozo = (tipo, d) => {
    const t = Buffer.concat([Buffer.from(tipo), d]);
    const n = Buffer.alloc(4); n.writeUInt32BE(d.length);
    const c = Buffer.alloc(4); c.writeUInt32BE(crc32(t));
    return Buffer.concat([n, t, c]);
  };
  const ihdr = Buffer.from([0, 0, 0, 4, 0, 0, 0, 4, 8, 2, 0, 0, 0]);
  const fila = Buffer.from([0, ...Array(4).fill([rojo, 40, 200]).flat()]);
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), trozo('IHDR', ihdr),
    trozo('IDAT', deflateSync(Buffer.concat(Array(4).fill(fila)))), trozo('IEND', Buffer.alloc(0))]);
}
function sql(q) {
  const salida = execFileSync('bash', [join(AQUI, 'copia.sh'), 'sql', q], { encoding: 'utf8' });
  const lineas = salida.split('\n');
  if (!/^[-+]+$/.test(lineas[1] ?? '')) return salida.trim();
  return lineas.slice(2, lineas.findIndex((l) => /^\(\d+ rows?\)/.test(l))).map((l) => l.trim()).join('\n');
}
const claims = (jwt) => JSON.parse(Buffer.from(jwt.split('.')[1], 'base64url'));

async function cuenta(etiqueta) {
  const email = `aud-${etiqueta}-${RUN}@example.com`;
  let r;
  for (let i = 0; i < 6; i++) {
    r = await pide('POST', `${API}/auth/register`, { json: { email, password: PASS } });
    if (r.s !== 429) break;
  }
  if (r.s !== 201) throw new Error(`registro ${etiqueta}: ${r.s} ${r.texto}`);
  const l = await pide('POST', `${API}/auth/login`, { json: { email, password: PASS } });
  if (l.s !== 200) throw new Error(`acceso ${etiqueta}: ${l.s} ${l.texto}`);
  const c = claims(l.datos.access_token);
  return { email, jwt: l.datos.access_token, id: c.sub, sid: c.sid, cookie: (l.h.get('set-cookie') ?? '').split(';')[0] };
}
async function tokenAsistente(u, nombre) {
  const r = await pide('POST', `${API}/devices/assistant`, { token: u.jwt, json: { device_name: nombre } });
  if (r.s !== 201) throw new Error(`asistente: ${r.s} ${r.texto}`);
  return { token: r.datos.device_token, id: r.datos.device_id };
}
async function emparejar(u, nombre) {
  const p = await pide('POST', `${API}/devices/pair`, { token: u.jwt });
  const r = await pide('POST', `${API}/devices/activate`, { json: { pairing_code: p.datos.pairing_code, device_name: nombre } });
  if (r.s !== 200) throw new Error(`emparejar: ${p.s} ${r.s} ${r.texto}`);
  return { token: r.datos.device_token, id: r.datos.device_id };
}
async function crea(u, campos) {
  const r = await pide('POST', `${API}/entries/`, { token: u.jwt ?? u, form: formulario(campos) });
  if (r.s !== 201) throw new Error(`crear entrada: ${r.s} ${r.texto}`);
  return r.datos;
}

// ---------- Preparación ----------
const A = await cuenta('a');
const B = await cuenta('b');
const V = await cuenta('v'); // víctima desechable para las pruebas de alcance
A.asis = await tokenAsistente(A, `asis-${SECRETO}`);
A.ext = await emparejar(A, `ext-${SECRETO}`);
B.asis = await tokenAsistente(B, 'asis-b');
B.ext = await emparejar(B, 'ext-b');
V.asis = await tokenAsistente(V, 'asis-v');
V.ext = await emparejar(V, 'ext-v');

let entradaA = await crea(A, { title: SECRETO, type: 'manga', status: 'watching', rating: 5, notes: `nota ${SECRETO}`, progress_total: 100, cover_image: { bytes: png(10) } });
for (const n of [3, 7]) await pide('POST', `${API}/entries/${entradaA.id}/progress`, { token: A.jwt, json: { new_value: n, note: `avance ${SECRETO}` } });
const entradaB = await crea(B, { title: `propia-b-${RUN}`, type: 'manga', status: 'watching', progress_total: 100 });
for (const n of [1, 2]) await pide('POST', `${API}/entries/${entradaB.id}/progress`, { token: B.jwt, json: { new_value: n } });
const avatarA = await pide('POST', `${API}/users/me/avatar`, { token: A.jwt, form: formulario({ avatar: { bytes: png(200) } }) });
if (avatarA.s !== 200) throw new Error(`avatar A: ${avatarA.s} ${avatarA.texto}`);
const rutaAvatar = avatarA.datos.avatar_url;
const bytesAvatar = (await pide('GET', rutaAvatar)).bytes;

// Conversación y propuestas de A: se insertan por SQL para no depender del modelo.
const conv = randomUUID();
const [propGuardar, propDescartar] = [randomUUID(), randomUUID()];
const propuesta = (id) => ({ id, action: 'update', status: 'pending', title: SECRETO, type: 'manga',
  changes: [{ field: 'rating', before: '5', after: '1' }], args: { entry_id: entradaA.id, rating: 1.0 } });
sql(`INSERT INTO conversations (id,user_id,title) VALUES ('${conv}','${A.id}','chat ${SECRETO}');
 INSERT INTO chat_messages (id,conversation_id,role,content,metadata) VALUES ('${randomUUID()}','${conv}','assistant','msg ${SECRETO}','${JSON.stringify({ proposals: [propuesta(propGuardar), propuesta(propDescartar)] })}');`);

// Foto de todo lo de A, para comprobar al final que B no ha tocado nada.
const foto = () => sql(`SELECT md5(concat(
  (SELECT row_to_json(u)::text FROM users u WHERE id='${A.id}'),
  (SELECT json_agg(e ORDER BY e.id)::text FROM entries e WHERE user_id='${A.id}'),
  (SELECT json_agg(p ORDER BY p.id)::text FROM progress_events p JOIN entries e ON e.id=p.entry_id WHERE e.user_id='${A.id}'),
  (SELECT json_agg(c ORDER BY c.id)::text FROM conversations c WHERE user_id='${A.id}'),
  (SELECT string_agg(m.content||m.metadata::text, '' ORDER BY m.id) FROM chat_messages m JOIN conversations c ON c.id=m.conversation_id WHERE c.user_id='${A.id}'),
  (SELECT string_agg(concat(d.id,d.device_name,d.is_revoked), '' ORDER BY d.id) FROM device_tokens d WHERE user_id='${A.id}'),
  (SELECT string_agg(concat(s.id,s.revoked_at), '' ORDER BY s.id) FROM auth_sessions s WHERE user_id='${A.id}')))`);
const antes = foto();

// ---------- 1. Sin sesión y con tokens falsos: todo lo privado responde 401 ----------
const rellena = (ruta, ids = {}) => ruta.replace(/\{(\w+)\}/g, (_, n) => ids[n] ?? randomUUID());
const cuerpoPara = (o) => {
  const tipos = Object.keys(o.op.requestBody?.content ?? {});
  if (!tipos.length) return {};
  if (tipos.some((t) => t.startsWith('multipart'))) return { form: formulario({ title: 'x', type: 'manga', cover_image: { bytes: png(1) }, avatar: { bytes: png(1) } }) };
  return { json: {} };
};
const b64 = (o) => Buffer.from(JSON.stringify(o)).toString('base64url');
const cargaA = { ...claims(A.jwt) };
const firmaFalsa = `${b64({ alg: 'HS256', typ: 'JWT' })}.${b64(cargaA)}`;
const falsos = {
  'sin cabecera': undefined,
  basura: 'no-es-un-token',
  'alg=none': `${b64({ alg: 'none' })}.${b64(cargaA)}.`,
  'otra clave': `${firmaFalsa}.${createHmac('sha256', 'clave-inventada').update(firmaFalsa).digest('base64url')}`,
  'carga de A con firma de B': `${A.jwt.split('.').slice(0, 2).join('.')}.${B.jwt.split('.')[2]}`,
  'dt_ inventado': `dt_${randomBytes(32).toString('hex')}`,
};
const privadas = operaciones.filter((o) => C[o.clave] && C[o.clave].acceso !== 'nadie');
for (const [nombre, token] of Object.entries(falsos)) {
  const malas = [];
  for (const o of privadas) {
    const r = await pide(o.metodo, rellena(o.ruta, { entry_id: entradaA.id, conversation_id: conv }), { token, ...cuerpoPara(o) });
    if (r.s !== 401) malas.push(`${o.clave}→${r.s}`);
  }
  prueba(`401 en las ${privadas.length} privadas: ${nombre}`, !malas.length, malas.join('; ') || 'todas 401');
}

// ---------- 2. Alcance de los tokens de dispositivo ----------
// Sobre la cuenta V y con ids inexistentes: lo que se deje pasar no destruye nada de A.
// `/devices/unpair` revoca el token con el que se llama: la prueba «a_device_unpairs_itself_and_no_other».
const conAlcance = privadas.filter((o) => C[o.clave].acceso !== 'dispositivo');
const permitido = { asistente: ['asistente', 'todos'], extension: ['todos'] };
for (const [tipo, token] of [['asistente', V.asis.token], ['extension', V.ext.token]]) {
  const malas = [];
  for (const o of conAlcance) {
    const debe = permitido[tipo].includes(C[o.clave].acceso);
    const r = await pide(o.metodo, rellena(o.ruta), { token, ...cuerpoPara(o) });
    if (debe === (r.s === 401)) malas.push(`${o.clave}→${r.s} (esperado ${debe ? 'permitido' : '401'})`);
  }
  prueba(`alcance del token de ${tipo} sobre las ${conAlcance.length} privadas`, !malas.length, malas.join('; ') || 'coincide con la clasificación');
}

// ---------- 3. B (web, asistente y extensión) contra los recursos de A ----------
const e = `${API}/entries/${entradaA.id}`;
const c = `${API}/ai/conversations/${conv}`;
const ataques = [
  ['GET entrada', 'GET', e, {}, 404, 'todos'],
  ['POST progreso', 'POST', `${e}/progress`, { json: { new_value: 99 } }, 404, 'todos'],
  ['PUT entrada', 'PUT', e, { json: { title: 'pisado', notes: 'pisado' } }, 404, 'asistente'],
  ['DELETE entrada', 'DELETE', e, {}, 404, 'asistente'],
  ['PUT vínculo de catálogo', 'PUT', `${e}/catalog-link`, { json: { external_id: '1' } }, 404, 'web'],
  ['POST portada', 'POST', `${e}/cover`, { form: () => formulario({ cover_image: { bytes: png(99) } }) }, 404, 'web'],
  ['GET detalle', 'GET', `${e}/details`, {}, 404, 'web'],
  ['GET historial', 'GET', `${e}/progress/history`, {}, 404, 'web'],
  ['POST reinicio', 'POST', `${e}/progress/reset`, { json: { reason: 'x', new_progress_total: 5 } }, 404, 'web'],
  ['GET conversación', 'GET', c, {}, 404, 'web'],
  ['DELETE conversación', 'DELETE', c, {}, 404, 'web'],
  ['guardar propuesta', 'POST', `${c}/proposals/${propGuardar}/save`, {}, 404, 'web'],
  ['descartar propuesta', 'POST', `${c}/proposals/${propDescartar}/discard`, {}, 404, 'web'],
  ['DELETE sesión', 'DELETE', `${API}/auth/sessions/${A.sid}`, {}, 404, 'web'],
  ['DELETE dispositivo', 'DELETE', `${API}/devices/${A.ext.id}`, {}, 404, 'web'],
  ['chat en conversación ajena', 'POST', `${API}/ai/chat`, { json: { conversation_id: conv, messages: [{ role: 'user', content: 'hola' }] } }, 404, 'web'],
  ['recomendaciones en conversación ajena', 'POST', `${API}/ai/recommendations`, { json: { conversation_id: conv, type: 'manga' } }, 404, 'web'],
];
const propias = await Promise.all([B.jwt, B.asis.token, B.ext.token].map((t) => pide('GET', `${API}/entries/${entradaB.id}`, { token: t })));
prueba('control: los tres tokens de B funcionan sobre lo suyo', propias.every((r) => r.s === 200), propias.map((r) => r.s).join(','));
for (const [nombre, metodo, ruta, extra, esperado, acceso] of ataques) {
  const tokens = { web: B.jwt };
  if (acceso !== 'web') tokens.asistente = B.asis.token;
  if (acceso === 'todos') tokens.extension = B.ext.token;
  const res = [];
  for (const [tipo, token] of Object.entries(tokens)) {
    const r = await pide(metodo, ruta, { ...extra, form: extra.form?.(), token });
    res.push({ tipo, s: r.s, fuga: r.texto.includes(SECRETO), t: r.texto.slice(0, 90) });
  }
  prueba(`B contra A: ${nombre}`, res.every((r) => r.s === esperado && !r.fuga), res.map((r) => `${r.tipo}=${r.s}${r.s !== esperado ? ' ' + r.t : ''}`).join(' '));
}
// YouTube valida antes la configuración del proveedor: solo vale como prueba si llega a mirar la conversación.
const yt = await pide('POST', `${API}/ai/youtube`, { token: B.jwt, json: { conversation_id: conv, channel_urls: ['https://www.youtube.com/@canal'] } });
if (yt.s === 404) prueba('B contra A: YouTube en conversación ajena', !yt.texto.includes(SECRETO), `404 ${yt.texto.slice(0, 80)}`);
else nota('YouTube en conversación ajena, sin cubrir', `${yt.s} ${yt.texto.slice(0, 100)}`);
const reservadas = await Promise.all(['pair', 'activate'].map((n) => pide('DELETE', `${API}/devices/${n}`, { token: B.jwt })));
prueba('alias DELETE /devices/pair y /activate no revocan nada', reservadas.every((r) => r.s === 422), reservadas.map((r) => r.s).join(','));

// Cursor de historial de A usado por B sobre su propia entrada.
const hA = await pide('GET', `${e}/progress/history?limit=1`, { token: A.jwt });
const cursorA = hA.datos?.next_cursor;
if (!cursorA) prueba('control: A obtiene cursor de historial', false, `${hA.s} ${hA.texto.slice(0, 150)}`);
else {
  const r = await pide('GET', `${API}/entries/${entradaB.id}/progress/history?cursor=${encodeURIComponent(cursorA)}`, { token: B.jwt });
  const r2 = await pide('GET', `${e}/progress/history?cursor=${encodeURIComponent(cursorA)}`, { token: B.jwt });
  prueba('cursor de A no le da a B datos de A', !r.texto.includes(SECRETO) && r2.s === 404, `en entrada propia=${r.s}, en la de A=${r2.s}`);
}

// Listados, búsquedas, resúmenes y exportación de B: ni rastro de A.
for (const [nombre, ruta] of [
  ['lista y búsqueda', `${API}/entries/?search=${SECRETO}`], ['lista completa', `${API}/entries/?limit=100`],
  ['estadísticas', `${API}/stats/overview`], ['inicio', `${API}/home/me`], ['para ti', `${API}/home/for-you`],
  ['conversaciones', `${API}/ai/conversations`], ['sesiones', `${API}/auth/sessions`], ['dispositivos', `${API}/devices/`],
  ['perfil', `${API}/users/me`], ['exportación', `${API}/users/me/export`], ['Simkl', `${API}/integrations/simkl`],
]) {
  const r = await pide('GET', ruta, { token: B.jwt });
  const fuga = [SECRETO, A.id, entradaA.id, A.sid, A.ext.id, conv, A.email].filter((x) => r.texto.includes(x));
  prueba(`B solo ve lo suyo: ${nombre}`, r.s === 200 && !fuga.length, `${r.s}${fuga.length ? ' fuga=' + fuga : ''}`);
}

// Control positivo: A sí puede leer (lo destructivo se comprueba al final).
const control = [];
for (const ruta of [e, `${e}/details`, `${e}/progress/history`, c, `${API}/users/me/export`, `${API}/entries/?search=${SECRETO}`]) {
  const r = await pide('GET', ruta, { token: A.jwt });
  control.push(`${r.s}`);
}
prueba('control: A lee entrada, detalle, historial, conversación, exportación y búsqueda', control.every((s) => s === '200'), control.join(','));
prueba('nada de A ha cambiado tras los ataques (SQL)', foto() === antes, 'md5 de usuario, entradas, historial, chats, dispositivos y sesiones');

// ---------- 4. Identificadores de A metidos en el cuerpo ----------
const ajenos = { user_id: A.id, userId: A.id, owner_id: A.id, id: entradaA.id, entry_id: entradaA.id };
const colada = await pide('POST', `${API}/entries/`, { token: B.jwt, form: formulario({ ...ajenos, title: `colada-${RUN}`, type: 'manga', status: 'watching' }) });
prueba('crear con user_id/id de A: la entrada es de B', colada.s >= 400 || (colada.datos.id !== entradaA.id && sql(`SELECT user_id FROM entries WHERE id='${colada.datos.id}'`) === B.id), `${colada.s}`);
const upd = await pide('PUT', `${API}/entries/${entradaB.id}`, { token: B.jwt, json: { ...ajenos, notes: 'b' } });
prueba('editar con user_id/id de A: no cambia de dueño', sql(`SELECT user_id FROM entries WHERE id='${entradaB.id}'`) === B.id, `${upd.s}`);
const parse = await pide('POST', `${API}/import/parse`, { token: B.jwt, json: { ...ajenos, source: 'text', content: `${SECRETO} - manga - completado` } });
nota('importación parse', `${parse.s} ${parse.texto.slice(0, 160)}`);
const imp = await pide('POST', `${API}/import/execute`, { token: B.jwt, json: { ...ajenos, entries: [{ ...ajenos, title: SECRETO, type: 'manga', status: 'completed', rating: 1, current_progress: null, progress_total: null, year: null, notes: null, confidence: 1 }] } });
prueba('importar con user_id/id de A: se crea solo en B', imp.s === 200 && sql(`SELECT count(*) FROM entries WHERE user_id='${A.id}'`) === '1' && sql(`SELECT count(*) FROM entries WHERE user_id='${B.id}' AND title='${SECRETO}'`) === '1', `${imp.s} ${imp.texto.slice(0, 120)}`);
const perfil = await pide('PATCH', `${API}/users/me`, { token: B.jwt, json: { ...ajenos, email: A.email, bio: `bio-b-${RUN}` } });
prueba('editar perfil con id/email de A: no toca a A', sql(`SELECT email FROM users WHERE id='${B.id}'`) === B.email && sql(`SELECT coalesce(bio,'') FROM users WHERE id='${A.id}'`) === '', `${perfil.s}`);
await pide('POST', `${API}/users/me/avatar`, { token: B.jwt, form: formulario({ ...ajenos, avatar: { bytes: png(77) } }) });
await pide('DELETE', `${API}/users/me/avatar?user_id=${A.id}`, { token: B.jwt, json: ajenos });
const av = await pide('GET', rutaAvatar);
prueba('subir y borrar avatar de B no toca el de A', av.s === 200 && av.bytes.equals(bytesAvatar), `${av.s}`);
const reg = await pide('POST', `${API}/auth/register`, { json: { ...ajenos, id: A.id, email: `aud-x-${RUN}@example.com`, password: PASS } });
prueba('registrarse con el id de A no lo reutiliza', reg.s !== 201 || sql(`SELECT id FROM users WHERE email='aud-x-${RUN}@example.com'`) !== A.id, `${reg.s}`);
const pw = await pide('PUT', `${API}/users/me/password`, { token: B.jwt, json: { ...ajenos, email: A.email, current_password: PASS, new_password: `${PASS}-b` } });
const sigueA = await pide('GET', e, { token: A.jwt });
const sigueExt = await pide('GET', e, { token: A.ext.token });
prueba('cambiar la contraseña de B no afecta a A', sigueA.s === 200 && sigueExt.s === 200, `cambio=${pw.s} A web=${sigueA.s} ext=${sigueExt.s}`);
if (pw.s === 200) B.jwt = pw.datos?.access_token ?? B.jwt;
// Cambiar la contraseña revoca los tokens de dispositivo: sin renovarlos, MCP y CLI «pasarían» en falso.
B.asis = await tokenAsistente(B, 'asis-b2');
B.ext = await emparejar(B, 'ext-b2');

// ---------- 5. Simkl: el state de A no le sirve a B ----------
const estado = async (u) => {
  const r = await pide('POST', `${API}/integrations/simkl/authorize`, { token: u.jwt });
  const url = r.datos && Object.values(r.datos).find((v) => typeof v === 'string' && v.startsWith('http'));
  return { s: r.s, state: url && new URL(url).searchParams.get('state') };
};
const st = await estado(A);
if (!st.state) nota('Simkl sin cubrir', `authorize=${st.s}`);
else {
  const cb = (u) => pide('POST', `${API}/integrations/simkl/callback`, { token: u.jwt, json: { code: 'codigo-falso', state: st.state, iss: 'https://simkl.com' } });
  const rb = await cb(B);
  const ra = await cb(A);
  prueba('Simkl: B no puede canjear el state de A (A sí)', rb.s >= 400 && ra.s === 200, `B=${rb.s} A=${ra.s} ${ra.s !== 200 ? ra.texto.slice(0, 100) : ''}`);
  if (ra.s === 200) {
    await pide('PATCH', `${API}/integrations/simkl`, { token: B.jwt, json: { ...ajenos, send_changes: true } });
    await pide('DELETE', `${API}/integrations/simkl`, { token: B.jwt });
    prueba('Simkl: B no desconecta ni configura el de A', sql(`SELECT count(*) FROM simkl_connections WHERE user_id='${A.id}' AND NOT send_changes`) === '1', 'fila de A intacta');
  }
}

// ---------- 6. Diferencias que revelan existencia ----------
const inexistente = randomUUID();
for (const [nombre, metodo, plantilla, real, extra] of [
  ['entrada', 'GET', (id) => `${API}/entries/${id}`, entradaA.id, {}],
  ['historial', 'GET', (id) => `${API}/entries/${id}/progress/history`, entradaA.id, {}],
  ['conversación', 'GET', (id) => `${API}/ai/conversations/${id}`, conv, {}],
  ['sesión', 'DELETE', (id) => `${API}/auth/sessions/${id}`, A.sid, {}],
  ['dispositivo', 'DELETE', (id) => `${API}/devices/${id}`, A.ext.id, {}],
]) {
  const tiempos = [[], []];
  const respuestas = [new Set(), new Set()];
  for (let i = 0; i < 30; i++) {
    for (const k of i % 2 ? [0, 1] : [1, 0]) {
      const t = performance.now();
      const r = await pide(metodo, plantilla([real, inexistente][k]), { token: B.jwt, ...extra });
      tiempos[k].push(performance.now() - t);
      respuestas[k].add(`${r.s} ${r.texto}`);
    }
  }
  const [m1, m2] = tiempos.map((t) => t.sort((x, y) => x - y)[15]);
  prueba(`no revela existencia: ${nombre}`, [...respuestas[0]].join() === [...respuestas[1]].join(),
    `${[...respuestas[0]][0]?.slice(0, 60)} · mediana ajeno=${m1.toFixed(1)}ms inexistente=${m2.toFixed(1)}ms`);
}
const mismoTitulo = await pide('POST', `${API}/entries/`, { token: V.jwt, form: formulario({ title: SECRETO, type: 'manga', status: 'watching' }) });
prueba('repetir el título de A no revela que existe', mismoTitulo.s === 201, `${mismoTitulo.s}`);
const dup = await pide('POST', `${API}/auth/register`, { json: { email: A.email, password: PASS } });
nota('registro con un correo que ya existe', `${dup.s} ${dup.texto.slice(0, 120)}`);

// ---------- 7. Rutas fuera del contrato y /uploads ----------
const alias1 = await pide('GET', `${API}/entries?search=${SECRETO}`);
const alias2 = await pide('GET', `${API}/devices`);
prueba('alias sin barra: solo redirigen (307) y no dan datos', [alias1, alias2].every((r) => r.s === 307 && !r.texto.includes(SECRETO)),
  `${alias1.s}→${alias1.h.get('location')} ; ${alias2.s}→${alias2.h.get('location')}`);
// http.request no normaliza «..», a diferencia de fetch.
const crudo = (path) => new Promise((ok) => http.get({ host: '127.0.0.1', port: 8890, path }, (r) => {
  let t = ''; r.on('data', (d) => (t += d)); r.on('end', () => ok({ s: r.statusCode, t }));
}));
const travesias = [];
for (const p of ['/uploads/covers/', '/uploads/avatars/', '/uploads/covers/..%2f..%2fCargo.toml', '/uploads/covers/%2e%2e%2f%2e%2e%2fetc%2fpasswd', '/uploads/avatars/..%2f..%2f..%2fetc%2fpasswd', '/uploads/covers/../../etc/passwd']) {
  const r = await crudo(p);
  // nginx normaliza «..» y devuelve la página de la web: eso no es salir de la carpeta.
  const mala = !r.t.startsWith('<!') && /root:|\[package\]|\.webp|\.png/.test(r.t);
  travesias.push({ p, s: r.s, mala });
}
prueba('/uploads: sin listado ni salida de la carpeta', travesias.every((r) => !r.mala), travesias.map((r) => r.s).join(','));
const publicas = await Promise.all([entradaA.cover_image, rutaAvatar].map((u) => pide('GET', u)));
nota('portada y avatar de A sin sesión (URL conocida)', `${publicas.map((r) => r.s)} · ${entradaA.cover_image.replace(/[0-9a-f-]{36}/, '<uuid4>')} ${rutaAvatar.replace(/[0-9a-f-]{36}/, '<user_id>')}`);

// Las rutas de /uploads/covers solo las pone el servidor: con la de A, B podría borrar su
// fichero o impedir que se borre. La API la rechaza y los ficheros de A siguen ahí.
const x = await crea(B, { title: `x-${RUN}`, type: 'manga', status: 'watching' });
const rechazos = [];
for (const url of [entradaA.cover_image, `/uploads/covers/../avatars/${A.id}.webp`]) {
  rechazos.push((await pide('PUT', `${API}/entries/${x.id}`, { token: B.jwt, json: { cover_image: url } })).s);
}
const y = await pide('POST', `${API}/entries/`, { token: B.jwt, form: formulario({ title: `y-${RUN}`, type: 'manga', status: 'watching', cover_image_url: entradaA.cover_image }) });
rechazos.push(y.s);
prueba('B no puede usar la portada de A en sus entradas', rechazos.every((s) => s === 422), `editar, editar con «..» y crear: ${rechazos}`);
// El avatar no está en la carpeta de portadas: se acepta como dirección, pero no debe borrarse.
await pide('PUT', `${API}/entries/${x.id}`, { token: B.jwt, json: { cover_image: rutaAvatar } });
await pide('PUT', `${API}/entries/${x.id}`, { token: B.jwt, json: { cover_image: 'https://example.com/n.png' } });
if (y.s === 201) await pide('DELETE', `${API}/entries/${y.datos.id}`, { token: B.jwt });
await pide('DELETE', `${API}/entries/${x.id}`, { token: B.jwt });
const trasX = await Promise.all([entradaA.cover_image, rutaAvatar].map((u) => pide('GET', u)));
prueba('B no puede borrar la portada ni el avatar de A vía cover_image', trasX.every((r) => r.s === 200), trasX.map((r) => r.s).join(','));

// ---------- 8. MCP por HTTP ----------
let n = 0;
async function mcp(token, name, args = {}) {
  const r = await pide('POST', '/mcp', { token, cabeceras: { accept: 'application/json, text/event-stream' },
    json: { jsonrpc: '2.0', id: ++n, method: 'tools/call', params: { name, arguments: args } } });
  const linea = r.texto.split('\n').find((l) => l.startsWith('data:'));
  const m = r.datos ?? (linea && JSON.parse(linea.slice(5)));
  return { s: r.s, error: !m?.result || !!m.result.isError, texto: m?.result?.content?.[0]?.text ?? r.texto };
}
const mcpA = await mcp(A.asis.token, 'get_entry', { id: entradaA.id });
prueba('MCP control: A lee su entrada', !mcpA.error && mcpA.texto.includes(SECRETO), `${mcpA.s} ${mcpA.error ? mcpA.texto.slice(0, 150) : ''}`);
for (const [nombre, args] of [['get_entry', { id: entradaA.id }], ['update_entry', { id: entradaA.id, title: 'pisado' }], ['update_progress', { id: entradaA.id, new_value: 90 }], ['delete_entry', { id: entradaA.id }]]) {
  const r = await mcp(B.asis.token, nombre, args);
  prueba(`MCP: B no puede ${nombre} de A`, r.error && !r.texto.includes(SECRETO), r.texto.slice(0, 80));
}
const mcpB = await mcp(B.asis.token, 'get_entry', { id: entradaB.id });
prueba('MCP control: B lee la suya', !mcpB.error, mcpB.texto.slice(0, 60).replace(/\n/g, ' '));
const travesia = await mcp(B.asis.token, 'get_entry', { id: `../users/me/export` });
prueba('MCP: con token de asistente, un id con «../» no saca nada fuera de su alcance', travesia.error, travesia.texto.slice(0, 80));
// H3: con un JWT configurado (tras «glyphlog login»), el mismo id sale de /entries/.
const fuera = await mcp(A.jwt, 'get_entry', { id: '../users/me/export' });
prueba('H3 MCP: get_entry solo lee entradas, aunque el id lleve «../»', fuera.error,
  fuera.error ? fuera.texto.slice(0, 80) : `devuelve la exportación completa: exported_at=${fuera.texto.includes('exported_at')} sessions=${fuera.texto.includes('"sessions"')}`);
const sinToken = await Promise.all([mcp(undefined, 'list_entries'), mcp(undefined, 'get_profile')]);
prueba('MCP sin Authorization no hereda el token de nadie', sinToken.every((r) => r.error), sinToken[0].texto.slice(0, 80));
await mcp(undefined, 'login', { email: A.email, password: PASS });
const trasLogin = await mcp(undefined, 'get_profile');
prueba('MCP: el login de A no deja sesión para la petición siguiente', trasLogin.error, trasLogin.texto.slice(0, 80));
const mezcla = await Promise.all(Array.from({ length: 40 }, (_, i) => mcp(i % 2 ? B.asis.token : A.asis.token, 'list_entries', { limit: 100 })));
const cruces = mezcla.filter((r, i) => r.error || (i % 2 ? r.texto.includes(entradaA.id) || !r.texto.includes(entradaB.id) : !r.texto.includes(entradaA.id) || r.texto.includes(entradaB.id)));
prueba('MCP: 40 peticiones simultáneas de A y B no se cruzan', !cruces.length, `${cruces.length} cruzadas o con error`);

// ---------- 9. CLI ----------
const casa = mkdtempSync(join(tmpdir(), 'glyph-cli-'));
const cli = (token, ...args) => spawnSync('node', [join(RAIZ, 'apps/cli/dist/cli.js'), ...args], {
  encoding: 'utf8', cwd: casa, timeout: 15000,
  env: { PATH: process.env.PATH, HOME: casa, XDG_CONFIG_HOME: join(casa, '.config'), GLYPHLOG_API_URL: BASE, ...(token && { GLYPHLOG_ACCESS_TOKEN: token }) },
});
const cliA = cli(A.asis.token, 'entries', 'show', entradaA.id);
prueba('CLI control: A ve su entrada', cliA.status === 0 && cliA.stdout.includes(SECRETO), `salida ${cliA.status} ${cliA.stderr.slice(0, 120)}`);
for (const args of [['show', entradaA.id], ['update', entradaA.id, '--title', 'pisado'], ['rm', entradaA.id, '--yes']].map((a) => ['entries', ...a]).concat([['progress', entradaA.id, '80']])) {
  const r = cli(B.asis.token, ...args);
  prueba(`CLI: B no puede «${args.filter((a) => !a.includes('-')).join(' ')}» sobre A`, /40[14]/.test(r.stderr + r.stdout) && r.status !== 0 && !(r.stdout + r.stderr).includes(SECRETO), (r.stderr || r.stdout).trim().slice(0, 100));
}
const cliB = cli(B.asis.token, 'entries', 'show', entradaB.id);
prueba('CLI control: B ve la suya', cliB.status === 0, `salida ${cliB.status}`);
const cliNada = cli(undefined, 'entries', 'list');
prueba('CLI sin configuración no lee nada', cliNada.status !== 0, (cliNada.stderr || '').trim().slice(0, 80));
rmSync(casa, { recursive: true, force: true });

// ---------- 10. Credenciales que deben morir ----------
prueba('A intacta antes de sus propias acciones (SQL)', sql(`SELECT concat(title,'|',rating::int,'|',current_progress::int) FROM entries WHERE id='${entradaA.id}'`) === `${SECRETO}|5|7`, 'título, nota y progreso');
const g = await pide('POST', `${c}/proposals/${propGuardar}/save`, { token: A.jwt });
prueba('control: A guarda su propuesta y se aplica', g.s === 200, `${g.s} ${g.s !== 200 ? g.texto.slice(0, 120) : ''}`);
const ctrlDesc = await pide('POST', `${c}/proposals/${propDescartar}/discard`, { token: A.jwt });
const rev = await pide('DELETE', `${API}/devices/${A.ext.id}`, { token: A.jwt });
const muerto = await pide('GET', e, { token: A.ext.token });
prueba('control: A revoca su extensión y el token deja de valer', ctrlDesc.s === 200 && rev.s === 204 && muerto.s === 401, `descartar=${ctrlDesc.s} revocar=${rev.s} uso=${muerto.s}`);
const otraSesion = await pide('POST', `${API}/auth/login`, { json: { email: A.email, password: PASS } });
const cierre = await pide('DELETE', `${API}/auth/sessions/${A.sid}`, { token: otraSesion.datos.access_token });
const vieja = await pide('GET', e, { token: A.jwt });
prueba('control: cerrar la sesión de A invalida su JWT al momento', cierre.s === 204 && vieja.s === 401, `cerrar=${cierre.s} uso=${vieja.s}`);
const confirma = await pide('DELETE', `${API}/users/me`, { token: V.jwt, json: { confirmation: 'BORRAR', ...ajenos } });
const tras = await Promise.all([V.jwt, V.asis.token, V.ext.token].map((t) => pide('GET', `${API}/entries/`, { token: t })));
prueba('borrar la cuenta V invalida sus tokens y no toca a A', confirma.s === 204 && tras.every((r) => r.s === 401) && sql(`SELECT count(*) FROM users WHERE id='${A.id}'`) === '1',
  `borrar=${confirma.s} ${confirma.s !== 204 ? confirma.texto.slice(0, 100) : ''} usos=${tras.map((r) => r.s)}`);

// ---------- 11. Hallazgos ----------
// H1: el canje del código de emparejamiento no tiene límite de intentos.
const origen = ip();
const intentos = [];
for (let i = 0; i < 60; i++) {
  const r = await pide('POST', `${API}/devices/activate`, { desde: origen, json: { pairing_code: `ZZ${String(i).padStart(4, '0')}`, device_name: 'intruso' } });
  intentos.push(r.s);
}
prueba('H1 el canje de códigos de emparejamiento limita los intentos', intentos.includes(429), `60 códigos falsos desde una IP: ${[...new Set(intentos)]}`);

// H2: B no puede anclar la portada de D, y esta desaparece al borrar la cuenta de D.
const D = await cuenta('d');
const dEntrada = await crea(D, { title: 'portada-d', type: 'manga', status: 'watching', cover_image: { bytes: png(123) } });
const ancla = await pide('POST', `${API}/entries/`, { token: B.jwt, form: formulario({ title: `ancla-${RUN}`, type: 'manga', status: 'watching', cover_image_url: dEntrada.cover_image }) });
prueba('H2 B no puede referenciar la portada de otra cuenta', ancla.s === 422, `${ancla.s}`);
const bajaD = await pide('DELETE', `${API}/users/me`, { token: D.jwt, json: { confirmation: 'BORRAR' } });
const queda = await pide('GET', dEntrada.cover_image);
prueba('H2 al borrar una cuenta, su portada desaparece', bajaD.s === 204 && queda.s === 404, `borrado=${bajaD.s} portada sin sesión después=${queda.s}`);

console.log(`\n${total - fallos}/${total} OK, ${fallos} FALLO`);
process.exit(fallos ? 1 : 0);
