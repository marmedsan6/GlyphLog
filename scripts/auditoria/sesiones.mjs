// Sesiones, contraseñas y dispositivos contra la copia de auditoría (etapa 7).
// Uso: node scripts/auditoria/sesiones.mjs     (antes: copia.sh arriba)
import { createHmac, randomBytes, randomInt } from 'node:crypto';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8890';
if (!/^http:\/\/127\.0\.0\.1:8890$/.test(BASE)) throw new Error('Solo contra la copia local');
const CLAVE = 'clave-inventada-para-la-copia-de-auditoria'; // la de compose.yml
const ORIGEN = 'https://glyphlog.qzz.io';
const PASS = 'Clave-inventada-1';

let fallos = 0;
const prueba = (nombre, bien, detalle = '') => {
  if (!bien) fallos += 1;
  console.log(`${bien ? 'OK   ' : 'FALLO'} | ${nombre} | ${detalle}`);
};
const ipLibre = () => `198.51.${randomInt(256)}.${randomInt(1, 255)}`;

async function api(metodo, ruta, { cuerpo, token, cookie, origen, ip = ipLibre() } = {}) {
  const headers = { 'X-Forwarded-For': ip };
  if (cuerpo !== undefined) headers['Content-Type'] = 'application/json';
  if (token) headers.Authorization = `Bearer ${token}`;
  if (cookie) headers.Cookie = `glyphlog_refresh=${cookie}`;
  if (origen) headers.Origin = origen;
  const r = await fetch(`${BASE}/api/v1${ruta}`, {
    method: metodo,
    headers,
    body: cuerpo === undefined ? undefined : JSON.stringify(cuerpo),
    redirect: 'manual',
  });
  const texto = await r.text();
  let datos = texto;
  try { datos = JSON.parse(texto); } catch { /* no era JSON */ }
  const puesta = r.headers.get('set-cookie') ?? '';
  return { estado: r.status, datos, puesta, cookie: /glyphlog_refresh=([^;]*)/.exec(puesta)?.[1] };
}

const correo = () => `sesiones-${randomBytes(6).toString('hex')}@example.com`;
async function cuenta() {
  const email = correo();
  const r = await api('POST', '/auth/register', { cuerpo: { email, password: PASS } });
  if (r.estado !== 201) throw new Error(`Registro: ${r.estado} ${JSON.stringify(r.datos)}`);
  return { email, token: r.datos.access_token, cookie: r.cookie, puesta: r.puesta, codigo: r.datos.recovery_code, id: r.datos.user.id };
}
const entrar = (email, password = PASS, extra = {}) =>
  api('POST', '/auth/login', { cuerpo: { email, password }, ...extra });
const vale = async (token) => (await api('GET', '/users/me', { token })).estado;

const b64 = (o) => Buffer.from(JSON.stringify(o)).toString('base64url');
const firmar = (cabecera, datos, clave) => {
  const base = `${b64(cabecera)}.${b64(datos)}`;
  return `${base}.${clave ? createHmac('sha256', clave).update(base).digest('base64url') : ''}`;
};

// ── Token de acceso ─────────────────────────────────────────────────────────
const a = await cuenta();
const datosA = JSON.parse(Buffer.from(a.token.split('.')[1], 'base64url'));
const HS = { typ: 'JWT', alg: 'HS256' };
prueba('control: el token propio vale', (await vale(a.token)) === 200);
prueba('control: uno firmado aquí con la clave de la copia vale', (await vale(firmar(HS, datosA, CLAVE))) === 200);
const ahora = Math.floor(Date.now() / 1000);
for (const [nombre, token] of [
  ['caducado', firmar(HS, { ...datosA, iat: ahora - 7200, exp: ahora - 3600 }, CLAVE)],
  ['firmado con otra clave', firmar(HS, datosA, 'otra')],
  ['alg none', firmar({ typ: 'JWT', alg: 'none' }, datosA, '')],
  ['emitido en el futuro', firmar(HS, { ...datosA, iat: ahora + 3600 }, CLAVE)],
  ['de una sesión inventada', firmar(HS, { ...datosA, sid: crypto.randomUUID() }, CLAVE)],
  ['de otra persona con mi sesión', firmar(HS, { ...datosA, sub: crypto.randomUUID() }, CLAVE)],
]) {
  const estado = await vale(token);
  prueba(`token ${nombre}: rechazado`, estado === 401, `HTTP ${estado}`);
}

// ── Cookie y origen ─────────────────────────────────────────────────────────
prueba('cookie HttpOnly, Secure, SameSite=Lax y limitada a /api/v1/auth',
  ['HttpOnly', 'Secure', 'SameSite=Lax', 'Path=/api/v1/auth'].every((x) => a.puesta.includes(x)),
  a.puesta.replace(/=rt_[^;]+/, '=…'));
for (const origen of ['https://malo.example', 'null', 'http://glyphlog.qzz.io', 'https://glyphlog.qzz.io.malo.example']) {
  const r1 = await api('POST', '/auth/refresh', { cookie: a.cookie, origen });
  const r2 = await api('POST', '/auth/logout', { cookie: a.cookie, origen });
  prueba(`renovar y salir desde ${origen}: 403`, r1.estado === 403 && r2.estado === 403, `${r1.estado} y ${r2.estado}`);
}
prueba('la cookie sola no abre datos', (await api('GET', '/users/me', { cookie: a.cookie })).estado === 401);

// ── Renovación ──────────────────────────────────────────────────────────────
const dos = await Promise.all([1, 2].map(() => api('POST', '/auth/refresh', { cookie: a.cookie, origen: ORIGEN })));
prueba('dos pestañas renuevan a la vez', dos.every((r) => r.estado === 200), dos.map((r) => r.estado).join(', '));
const { execFileSync } = await import('node:child_process');
const sql = (q) => execFileSync('bash', [`${import.meta.dirname}/copia.sh`, 'sql', q], { encoding: 'utf8' });
sql(`UPDATE auth_sessions SET rotated_at = now() - interval '2 minutes' WHERE user_id = '${a.id}' AND rotated_at IS NOT NULL`);
const robo = await api('POST', '/auth/refresh', { cookie: a.cookie, origen: ORIGEN });
const tras = await api('POST', '/auth/refresh', { cookie: dos[0].cookie, origen: ORIGEN });
prueba('reutilizar una cookie vieja pasado el minuto cierra la sesión entera',
  robo.estado === 401 && tras.estado === 401 && (await vale(a.token)) === 401, `${robo.estado}, ${tras.estado}`);

// ── Qué se cierra y cuándo ──────────────────────────────────────────────────
async function conTodo() {
  const c = await cuenta();
  const otra = await entrar(c.email);
  const asistente = await api('POST', '/devices/assistant', { token: c.token, cuerpo: { device_name: 'prueba' } });
  const par = await api('POST', '/devices/pair', { token: c.token });
  const disp = await api('POST', '/devices/activate', { cuerpo: { pairing_code: par.datos.pairing_code, device_name: 'prueba' } });
  return { ...c, otra: otra.datos.access_token, otraCookie: otra.cookie, asistente: asistente.datos.device_token, disp: disp.datos.device_token };
}
const estados = async (c) => Promise.all([c.otra, c.asistente, c.disp].map(async (t) => (await api('GET', '/entries/', { token: t })).estado));

const b = await conTodo();
prueba('control: otra sesión, asistente y dispositivo funcionan', (await estados(b)).every((e) => e === 200), (await estados(b)).join(', '));
await api('POST', '/auth/logout', { cookie: b.otraCookie, origen: ORIGEN });
prueba('salir anula al momento el token de acceso de esa sesión', (await vale(b.otra)) === 401);
prueba('salir en un dispositivo no cierra el otro', (await vale(b.token)) === 200);

const c = await conTodo();
const cambio = await api('PUT', '/users/me/password', { token: c.token, cuerpo: { current_password: PASS, new_password: 'Otra-inventada-2' } });
prueba('cambiar la contraseña cierra todo lo demás', cambio.estado === 200 && (await estados(c)).every((e) => e === 401) && (await vale(c.token)) === 200, `${cambio.estado}; ${(await estados(c)).join(', ')}`);

const d = await conTodo();
const rec = await api('POST', '/auth/recover', { cuerpo: { email: d.email, recovery_code: d.codigo, new_password: 'Otra-inventada-3' } });
prueba('recuperar la cuenta cierra todo', rec.estado === 200 && (await estados(d)).every((e) => e === 401) && (await vale(d.token)) === 401, `${rec.estado}; ${(await estados(d)).join(', ')}`);
const rec2 = await api('POST', '/auth/recover', { cuerpo: { email: d.email, recovery_code: d.codigo, new_password: 'Otra-inventada-4' } });
prueba('el código de recuperación no sirve dos veces', rec2.estado === 400, `HTTP ${rec2.estado}`);

// ── Fuerza bruta ────────────────────────────────────────────────────────────
const e = await cuenta();
// Diez intentos cada vez; `ip(n)` decide desde qué dirección llega cada uno.
async function intentos(ip, email = () => e.email) {
  const r = [];
  for (let n = 0; n < 10; n += 1) r.push((await entrar(email(n), 'mala', { ip: ip(n) })).estado);
  return r;
}
const cortados = (r) => r.filter((x) => x === 429).length;
const fija = ipLibre();
let r = await intentos(() => fija);
prueba('acceso: una misma IP se corta', cortados(r) > 0, r.join(' '));
const falsa = ipLibre();
r = await intentos((n) => `9.9.9.${n}, ${falsa}`);
prueba('acceso: inventar X-Forwarded-For por delante no evita el corte', cortados(r) > 0, r.join(' '));
const red = `2001:db8:${randomBytes(2).toString('hex')}:1`;
r = await intentos((n) => `${red}::${n + 1}`);
prueba('acceso: rotar direcciones de una misma red IPv6 /64 no evita el corte', cortados(r) > 0, r.join(' '));
r = [];
for (let n = 0; n < 10; n += 1) r.push((await api('POST', '/auth/register', { cuerpo: { email: correo(), password: PASS }, ip: `${red}::a:${n}` })).estado);
prueba('registro: rotar direcciones de una misma red IPv6 /64 no evita el corte', cortados(r) > 0, r.join(' '));

const unaIp = ipLibre();
const inicio = performance.now();
const lote = [];
for (let n = 0; n < 6; n += 1)
  lote.push(...(await Promise.all(Array.from({ length: 50 }, () =>
    api('POST', '/devices/activate', { ip: unaIp, cuerpo: { pairing_code: randomBytes(3).toString('hex').toUpperCase(), device_name: 'x' } })))).map((x) => x.estado));
const ritmo = lote.length / ((performance.now() - inicio) / 1000);
prueba('emparejar: una misma IP no puede probar códigos sin límite', cortados(lote) > 0,
  `300 intentos, ${cortados(lote)} cortados, ${ritmo.toFixed(0)}/s; en los 5 min de un código: ${((ritmo * 300 / 2 ** 24) * 100).toFixed(1)} % de acertar`);
const respuesta = await api('POST', '/devices/activate', { cuerpo: { pairing_code: 'ABCDEF', device_name: 'x' } });
prueba('emparejar: control, el intento estaba bien formado', respuesta.estado === 404, `HTTP ${respuesta.estado}`);

// ── ¿Se puede saber qué correos tienen cuenta? ──────────────────────────────
const mediana = (x) => x.toSorted((p, q) => p - q)[Math.floor(x.length / 2)];
// Cada correo admite 10 fallos en 15 minutos: se miden 9 por correo, con correos sin estrenar.
async function tiempos(email) {
  const t = [];
  for (let n = 0; n < 9; n += 1) { const t0 = performance.now(); await entrar(email, 'mala'); t.push(performance.now() - t0); }
  return mediana(t);
}
const [existe, inventado] = [(await cuenta()).email, correo()];
const [hay, noHay] = [await tiempos(existe), await tiempos(inventado)];
prueba('acceso: tarda lo mismo exista o no la cuenta', Math.abs(hay - noHay) < 0.15 * hay, `${hay.toFixed(0)} y ${noHay.toFixed(0)} ms`);
const iguales = (x, y) => JSON.stringify(x.datos) === JSON.stringify(y.datos) && x.estado === y.estado;
const [m1, m2] = [await entrar(existe, 'mala'), await entrar(inventado, 'mala')];
prueba('acceso: mismo mensaje exista o no', m1.estado === 401 && iguales(m1, m2), `HTTP ${m1.estado} y ${m2.estado}`);
const [c1, c2] = [await entrar(existe, 'mala'), await entrar(inventado, 'mala')];
prueba('acceso: el corte por correo llega igual exista o no', c1.estado === 429 && c2.estado === 429 && c1.datos?.code === c2.datos?.code, `HTTP ${c1.estado} y ${c2.estado}`);

// ── ¿Frenan los accesos a los demás? ────────────────────────────────────────
const medir = async (veces) => { const t = []; for (let n = 0; n < veces; n += 1) { const t0 = performance.now(); await vale(e.token); t.push(performance.now() - t0); } return mediana(t); };
const reposo = await medir(15);
const oleada = Promise.all(Array.from({ length: 20 }, () => entrar(e.email, 'mala')));
const ocupado = await medir(8);
const cont = await oleada;
prueba('20 accesos a la vez no bloquean a los demás', ocupado < 250, `perfil: ${reposo.toFixed(0)} ms en reposo, ${ocupado.toFixed(0)} ms durante; ${cont.filter((x) => x.estado === 401).length} de 20 respondidos`);

console.log(fallos ? `\n${fallos} fallos` : '\nTodo bien');
process.exit(fallos ? 1 : 0);
