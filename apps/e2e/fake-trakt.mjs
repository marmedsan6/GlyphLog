// Trakt falso para las pruebas E2E de series y películas.
//
// La API de GlyphLog busca y pide fichas a un Trakt que, en las pruebas, es este
// servidor: sin dependencias, sin red y con datos fijos. Contesta lo mismo que
// api.trakt.tv en las rutas que lee apps/api-rust/src/trakt_client.rs.
//
// Cómo arrancarlo: apps/e2e/AGENTS.md.
//
// Datos:
//   - Serie 3001, «El faro de Sal»: 3 temporadas de 3 + 2 + 2 episodios. El
//     último de la T3 se emite en 2099, así que la serie va 6 de 7 y sigue en
//     emisión.
//   - Películas 3002 («Dune», 1984) y 3003 («Dune», 2021): mismo título, otro año.

import http from 'node:http';

const PORT = 18999;

// WebP válido de 3x4 (60 bytes): la API rechaza lo que no empiece por RIFF....WEBP.
const WEBP = Buffer.from(
  'UklGRjQAAABXRUJQVlA4ICgAAACwAQCdASoDAAQAAgA0JaACdLoABDAAAP7tzt/hx356vy/7jsDdd4gA',
  'base64'
);

const episode = (number, firstAired) => ({ number, first_aired: firstAired });

const SHOW = {
  title: 'Salt Lighthouse',
  original_title: 'Salt Lighthouse',
  year: 2019,
  status: 'returning series',
  language: 'en',
  overview: 'A lighthouse keeper writes down every ship that goes past.',
  runtime: 45,
  network: 'Bahía TV',
  ids: { trakt: 3001, slug: 'salt-lighthouse', imdb: 'tt03001001' },
  available_translations: ['en', 'es'],
  genres: ['drama', 'science-fiction'],
  images: {
    poster: ['media.trakt.tv/3001-poster.webp'],
    fanart: ['media.trakt.tv/3001-fanart.webp'],
  },
  rating: 8.1,
  votes: 640,
};

// Temporadas de la serie: (episodios, emitidos) y la fecha de cada episodio.
// La 0 son los especiales y no cuenta para el total.
const SEASONS = [
  {
    number: 0,
    episodes: [episode(1, '2019-01-05T21:00:00.000Z'), episode(2, '2019-01-06T21:00:00.000Z')],
    aired: 2,
  },
  {
    number: 1,
    episodes: [
      episode(1, '2019-03-01T21:00:00.000Z'),
      episode(2, '2019-03-08T21:00:00.000Z'),
      episode(3, '2019-03-15T21:00:00.000Z'),
    ],
    aired: 3,
  },
  {
    number: 2,
    episodes: [episode(1, '2020-05-01T21:00:00.000Z'), episode(2, '2020-05-08T21:00:00.000Z')],
    aired: 2,
  },
  {
    number: 3,
    episodes: [episode(1, '2021-09-01T21:00:00.000Z'), episode(2, '2099-01-01T21:00:00.000Z')],
    aired: 1,
  },
];

const MOVIES = [
  {
    title: 'Dune',
    original_title: 'Dune',
    year: 1984,
    status: 'released',
    language: 'en',
    overview: 'A spice planet and a family that loses it.',
    runtime: 137,
    ids: { trakt: 3002, slug: 'dune-1984', imdb: 'tt03002002' },
    available_translations: ['en'],
    genres: ['science-fiction', 'adventure'],
    images: {
      poster: ['media.trakt.tv/3002-poster.webp'],
      fanart: ['media.trakt.tv/3002-fanart.webp'],
    },
    rating: 6.4,
    votes: 910,
  },
  {
    title: 'Dune',
    original_title: 'Dune',
    year: 2021,
    status: 'released',
    language: 'en',
    overview: 'The same desert, filmed again.',
    runtime: 155,
    ids: { trakt: 3003, slug: 'dune-2021', imdb: 'tt03003003' },
    available_translations: ['en'],
    genres: ['science-fiction', 'adventure'],
    images: {
      poster: ['media.trakt.tv/3003-poster.webp'],
      fanart: ['media.trakt.tv/3003-fanart.webp'],
    },
    rating: 7.9,
    votes: 2400,
  },
];

const RELATED_SHOW = {
  title: 'Salt Lighthouse: The Coast',
  year: 2021,
  status: 'ended',
  language: 'en',
  ids: { trakt: 3004, slug: 'salt-lighthouse-the-coast' },
  genres: ['drama'],
  images: { poster: ['media.trakt.tv/3004-poster.webp'] },
};

const PEOPLE = {
  cast: [
    { person: { name: 'Ana Ruiz' }, characters: ['Marta'] },
    { person: { name: 'Luis Vega' }, characters: ['El farero'] },
  ],
  crew: { directing: [{ person: { name: 'Coque Salas' }, jobs: ['Director'] }] },
};

const TRANSLATIONS = {
  shows: {
    3001: [
      {
        title: 'El faro de Sal',
        overview: 'Un farero anota cada barco que pasa.',
        language: 'es',
        country: 'es',
      },
    ],
  },
  movies: { 3002: [], 3003: [] },
};

const works = { shows: new Map([[3001, SHOW]]), movies: new Map(MOVIES.map((m) => [m.ids.trakt, m])) };

function send(res, status, body, type = 'application/json') {
  const payload = typeof body === 'string' || Buffer.isBuffer(body) ? body : JSON.stringify(body);
  res.writeHead(status, { 'content-type': type, 'content-length': Buffer.byteLength(payload) });
  res.end(payload);
}

/** Búsqueda: el título original o su traducción española contienen lo escrito. */
function searchResults(group, query) {
  const needle = query.toLowerCase();
  const matches = [...works[group].values()].filter((work) => {
    const spanish = (TRANSLATIONS[group][work.ids.trakt] ?? []).map((row) => row.title);
    return [work.title, work.original_title, ...spanish]
      .filter(Boolean)
      .some((title) => title.toLowerCase().includes(needle));
  });
  return matches.map((work) => ({ type: group === 'shows' ? 'show' : 'movie', score: 100, [group === 'shows' ? 'show' : 'movie']: work }));
}

function route(method, url) {
  const { pathname, searchParams } = url;

  if (method !== 'GET') return null;

  const search = pathname.match(/^\/search\/(show|movie|movie,show)$/);
  if (search) {
    const query = searchParams.get('query') ?? '';
    const groups = search[1] === 'show' ? ['shows'] : search[1] === 'movie' ? ['movies'] : ['shows', 'movies'];
    return groups.flatMap((group) => searchResults(group, query));
  }

  const image = pathname.match(/^\/img\/(shows|movies)\/\d+\/medium\/(poster|fanart)\.webp$/);
  if (image) return { image: true };

  const item = pathname.match(/^\/(shows|movies)\/(\d+)$/);
  if (item) return works[item[1]].get(Number(item[2])) ?? 'missing';

  const seasons = pathname.match(/^\/shows\/(\d+)\/seasons$/);
  if (seasons) {
    if (Number(seasons[1]) !== SHOW.ids.trakt) return 'missing';
    return SEASONS.map((season) => ({
      number: season.number,
      episode_count: season.episodes.length,
      aired_episodes: season.aired,
      episodes: season.episodes,
    }));
  }

  const people = pathname.match(/^\/(shows|movies)\/(\d+)\/people$/);
  if (people) return works[people[1]].has(Number(people[2])) ? PEOPLE : 'missing';

  const related = pathname.match(/^\/(shows|movies)\/(\d+)\/related$/);
  if (related) {
    if (!works[related[1]].has(Number(related[2]))) return 'missing';
    return related[1] === 'shows' ? [RELATED_SHOW] : [];
  }

  const translations = pathname.match(/^\/(shows|movies)\/(\d+)\/translations\/es$/);
  if (translations) {
    if (!works[translations[1]].has(Number(translations[2]))) return 'missing';
    return TRANSLATIONS[translations[1]][translations[2]] ?? [];
  }

  return 'missing';
}

const server = http.createServer((request, response) => {
  const url = new URL(request.url ?? '/', `http://${request.headers.host ?? 'fake-trakt'}`);
  const answer = route(request.method ?? 'GET', url);

  if (answer === null || answer === 'missing') {
    console.log(`${request.method} ${url.pathname}${url.search} → 404`);
    return send(response, 404, { error: 'not found' });
  }
  if (answer.image) {
    console.log(`${request.method} ${url.pathname} → 200 (webp)`);
    return send(response, 200, WEBP, 'image/webp');
  }
  console.log(`${request.method} ${url.pathname}${url.search} → 200`);
  return send(response, 200, answer);
});

server.listen(PORT, '0.0.0.0', () => {
  console.log(`Trakt falso escuchando en 0.0.0.0:${PORT}`);
});
