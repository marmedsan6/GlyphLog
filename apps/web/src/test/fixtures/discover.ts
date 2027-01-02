import type {
  AnimeSeasonResponse,
  DiscoverAnimeItem,
  DiscoverGameItem,
  DiscoverMangaItem,
  GamesResponse,
  MangaResponse,
  ReleasesResponse,
  ReleaseType,
} from '@/types/discover'

// Datos inventados para los tests de la portada; ningún título es real a propósito.

export function makeAnime(overrides: Partial<DiscoverAnimeItem> = {}): DiscoverAnimeItem {
  return {
    id: 1001,
    title: 'Lantern Season',
    title_english: 'Lantern Season',
    title_romaji: 'Chouchin no Kisetsu',
    cover_url: 'https://img.example/lantern.jpg',
    cover_color: '#7a3b2a',
    score: 8.2,
    popularity: 90000,
    episodes: 12,
    studio: 'Studio Kiln',
    genres: ['Action', 'Sci-Fi'],
    season: 'fall',
    season_year: 2026,
    status: 'RELEASING',
    next_episode: null,
    ...overrides,
  }
}

export function makeManga(overrides: Partial<DiscoverMangaItem> = {}): DiscoverMangaItem {
  return {
    id: 2001,
    title: 'Paper Crane',
    title_english: 'Paper Crane',
    title_romaji: 'Orizuru',
    cover_url: 'https://img.example/crane.jpg',
    cover_color: '#35506a',
    score: 8.4,
    genres: ['Drama', 'Romance'],
    chapters: 120,
    year: 2024,
    ...overrides,
  }
}

export function makeGame(overrides: Partial<DiscoverGameItem> = {}): DiscoverGameItem {
  return {
    id: 3001,
    title: 'Ember & Iron',
    slug: 'ember-and-iron',
    cover_url: 'https://images.igdb.com/igdb/image/upload/t_cover_big/abc.jpg',
    release_date: '2026-12-04',
    year: 2026,
    platforms: ['PS5', 'PC'],
    hypes: 18400,
    genres: ['Role-playing (RPG)'],
    ...overrides,
  }
}

function animeList(prefix: string, count: number): DiscoverAnimeItem[] {
  return Array.from({ length: count }, (_, index) =>
    makeAnime({
      id: (prefix === 'Otoño' ? 1000 : 5000) + index,
      title: `${prefix} serie ${index + 1}`,
      title_english: `${prefix} serie ${index + 1}`,
      popularity: 90000 - index * 1000,
    })
  )
}

export function makeCurrentSeason(
  overrides: Partial<AnimeSeasonResponse> = {}
): AnimeSeasonResponse {
  const items = animeList('Otoño', 9)
  return {
    period: 'current',
    season: 'fall',
    year: 2026,
    total: 50,
    items,
    stats: {
      sample_size: 50,
      genres: [
        { name: 'Action', count: 26 },
        { name: 'Sci-Fi', count: 8 },
      ],
      top_rated: [
        makeAnime({ id: 1500, title: 'Mejor valorada uno', score: 8.8 }),
        makeAnime({ id: 1501, title: 'Mejor valorada dos', score: 8.6 }),
      ],
    },
    fetched_at: '2026-12-17T10:00:00Z',
    stale: false,
    ...overrides,
  }
}

export function makeNextSeason(overrides: Partial<AnimeSeasonResponse> = {}): AnimeSeasonResponse {
  return {
    period: 'next',
    season: 'winter',
    year: 2027,
    total: 30,
    items: animeList('Invierno', 9).map((item) => ({
      ...item,
      season: 'winter',
      season_year: 2027,
      status: 'NOT_YET_RELEASED',
    })),
    stats: null,
    fetched_at: '2026-12-17T10:00:00Z',
    stale: false,
    ...overrides,
  }
}

export function makeMangaResponse(
  list: MangaResponse['list'] = 'trending',
  items: DiscoverMangaItem[] = [makeManga()]
): MangaResponse {
  return { list, items, fetched_at: '2026-12-17T10:00:00Z', stale: false }
}

export function makeGamesResponse(
  window: GamesResponse['window'] = 'month',
  items: DiscoverGameItem[] = defaultGames()
): GamesResponse {
  return {
    window,
    from: window === 'month' ? '2026-12-01' : '2027-01-01',
    to: window === 'month' ? '2027-01-01' : '2027-04-01',
    items,
    fetched_at: '2026-12-17T10:00:00Z',
    stale: false,
  }
}

function defaultGames(): DiscoverGameItem[] {
  return [
    makeGame(),
    ...['Starfall Tactics', 'Ronin Drift', 'Hollow Lantern', 'Moonlit Atelier', 'Grave Circuit'].map(
      (title, index) =>
        makeGame({
          id: 3002 + index,
          title,
          slug: null,
          hypes: 9000 - index * 1000,
          release_date: '2026-12-11',
          platforms: ['PC'],
        })
    ),
  ]
}

export function makeReleases(type: ReleaseType, titles: string[]): ReleasesResponse {
  return {
    fetched_at: '2026-12-17T10:00:00Z',
    stale: false,
    items: titles.map((title, index) => ({
      type,
      title,
      year: 2026,
      cover_url: `/api/v1/external/images/shows/${index + 1}/ab/poster.webp`,
      genres: ['Drama', 'Sci-Fi', 'War'],
      score: 8.4,
      rating: null,
      external_source: 'trakt',
      external_id: String(5001 + index),
      season: null,
      progress_total: null,
      release_status: 'ongoing',
      entry_id: null,
    })),
  }
}
