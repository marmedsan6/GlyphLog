// Proveedores falsos para la copia de auditoría: AniList, IGDB, Twitch, Steam, Simkl,
// Trakt, YouTube y un modelo con la API de OpenAI. Cuentan cada llamada que reciben.
//
//   GET  /__control            → { cuentas: { anilist: 3, … }, modo: { … } }
//   POST /__control/reiniciar  → pone las cuentas a cero y quita los modos
//   POST /__control/modo       → { "anilist": { "estado": 429, "espera": 2000 } }
//
// «estado» es el código HTTP que se devuelve (200 si falta) y «espera», los ms de retraso.
// «sinUso»: true quita `usage` de la respuesta del modelo.
// PUERTO=18991 arranca una segunda copia para probar cambios sin tocar la compartida.
import http from 'node:http';

const PORT = Number(process.env.PUERTO ?? 18990);
let cuentas = {};
let modo = {};

const json = (res, status, body, headers = {}) => {
  res.writeHead(status, { 'Content-Type': 'application/json', ...headers });
  res.end(JSON.stringify(body));
};

const leer = (texto) => {
  try {
    return JSON.parse(texto);
  } catch {
    return {};
  }
};
const PORTADA = 'https://example.invalid/portada.jpg';

// La obra lleva por título lo que se ha buscado, para que haya coincidencia exacta.
const obraAnilist = (titulo) => ({
  id: 154587,
  idMal: 52991,
  title: { romaji: titulo, english: titulo },
  coverImage: { large: PORTADA },
  seasonYear: 2023,
  startDate: { year: 2023 },
  season: 'FALL',
  status: 'FINISHED',
  episodes: 28,
  chapters: null,
  genres: ['Adventure'],
});

const serie = (titulo) => ({
  title: titulo,
  year: 2023,
  ids: { trakt: 1390, slug: 'inventada', imdb: 'tt0000001' },
  status: 'ended',
  genres: ['drama'],
  overview: 'Sinopsis inventada.',
  rating: 8.1,
  votes: 10,
  runtime: 45,
  images: { poster: ['inventada'], fanart: ['inventada'] },
});

// Lo que pide el prompt decide la forma: importación o recomendaciones.
function modelo(cuerpo) {
  const prompt = leer(cuerpo).messages?.at(-1)?.content ?? '';
  const respuesta = prompt.includes('Parse this')
    ? [{ title: 'Frieren', type: 'anime', status: 'watching', rating: 9, current_progress: 5,
        progress_total: 28, year: 2023, notes: null, confidence: 0.9 }]
    : [{ title: 'Frieren', type: 'anime', match_percentage: 90, reason: 'Inventada.',
        genres: ['Adventure'], year: 2023, similar_to: [] }];
  const content = JSON.stringify(respuesta);
  return {
    choices: [{ index: 0, finish_reason: 'stop', message: { role: 'assistant', content } }],
    // Unos cuatro caracteres por token.
    usage: { prompt_tokens: Math.ceil(prompt.length / 4), completion_tokens: Math.ceil(content.length / 4) },
  };
}

const respuestas = {
  twitch: () => ({ access_token: 'inventado', expires_in: 3600, token_type: 'bearer' }),
  anilist: (url, cuerpo) => {
    const { variables = {} } = leer(cuerpo);
    const obra = obraAnilist(variables.search ?? 'Frieren');
    const pagina = { media: [obra], pageInfo: { hasNextPage: false } };
    // `popular` y `topRated` son los alias de la consulta de temporada («Para ti»).
    return { data: { Page: pagina, popular: pagina, topRated: pagina, Media: obra } };
  },
  igdb: (url, cuerpo) => {
    if (url.pathname.endsWith('/game_time_to_beats'))
      return [{ game_id: 1942, hastily: 36000, count: 12 }];
    const titulo = cuerpo.match(/search "((?:[^"\\]|\\.)*)"/)?.[1] ?? 'Hollow Knight';
    return [{ id: 1942, name: titulo, slug: 'inventado', genres: [{ name: 'Adventure' }],
      cover: { image_id: 'co0000' }, first_release_date: 1487894400, total_rating_count: 100 }];
  },
  steam: () => ({
    response: {
      store_items: [],
      query_summary: { review_score: 8, total_reviews: 100, total_positive: 90, total_negative: 10 },
    },
  }),
  simkl: (url) => (url.pathname.endsWith('/sync/activities') ? { all: '2026-01-01T00:00:00Z' } : []),
  trakt: (url) => {
    const busqueda = url.pathname.match(/\/search\/([\w,]+)$/);
    if (!busqueda) return [];
    const tipo = busqueda[1] === 'movie' ? 'movie' : 'show';
    return [{ type: tipo, score: 1, [tipo]: serie(url.searchParams.get('query') ?? 'Dune') }];
  },
  youtube: (url) => {
    const p = url.searchParams;
    // Un handle que empieza por «noexiste» no tiene canal.
    if (url.pathname.endsWith('/channels') && p.get('forHandle')?.startsWith('noexiste'))
      return { items: [] };
    if (url.pathname.endsWith('/channels'))
      return { items: [{ id: p.get('id') ?? 'UCinventado',
        snippet: { title: 'Canal inventado', description: '' }, statistics: {} }] };
    if (p.get('type') === 'channel') return { items: [{ id: { channelId: 'UCinventado' } }] };
    return { items: Array.from({ length: Number(p.get('maxResults') ?? 1) }, (_, i) => ({
      id: { videoId: `video${i}` },
      snippet: { title: `Vídeo ${i}`, description: 'Hablamos de Frieren.',
        publishedAt: new Date().toISOString(), channelTitle: 'Canal inventado' },
    })) };
  },
  openai: (url, cuerpo) => modelo(cuerpo),
};

http
  .createServer(async (req, res) => {
    let cuerpo = '';
    for await (const parte of req) cuerpo += parte;
    const url = new URL(req.url, 'http://falso');
    const ruta = url.pathname;
    if (ruta === '/__control') return json(res, 200, { cuentas, modo });
    if (ruta === '/__control/reiniciar') {
      cuentas = {};
      modo = {};
      return json(res, 200, {});
    }
    if (ruta === '/__control/modo') {
      modo = { ...modo, ...JSON.parse(cuerpo) };
      return json(res, 200, { modo });
    }
    const proveedor = ruta.split('/')[1];
    cuentas[proveedor] = (cuentas[proveedor] ?? 0) + 1;
    const { estado = 200, espera = 0, sinUso = false } = modo[proveedor] ?? {};
    if (espera) await new Promise((listo) => setTimeout(listo, espera));
    if (estado !== 200) return json(res, estado, { error: 'inventado' }, { 'Retry-After': '60' });
    if (proveedor === 'trakt-img') {
      res.writeHead(200, { 'Content-Type': 'image/webp' });
      return res.end(Buffer.from('RIFF\x04\0\0\0WEBPVP8 ', 'latin1'));
    }
    const responder = respuestas[proveedor];
    if (!responder) return json(res, 404, {});
    const respuesta = responder(url, cuerpo);
    if (sinUso) delete respuesta.usage;
    return json(res, 200, respuesta);
  })
  .listen(PORT, '0.0.0.0', () => console.log(`Proveedores falsos en ${PORT}`));
