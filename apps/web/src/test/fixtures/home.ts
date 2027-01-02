import type {
  ContinuingItem,
  ForYouItem,
  ForYouResponse,
  HomeMeResponse,
  WeekPace,
} from '@/types/home'
import { makeAnime } from './discover'

// Datos inventados para los tests de la capa personal de la portada.

const WEEK_STARTS = [
  '2026-10-26',
  '2026-11-02',
  '2026-11-09',
  '2026-11-16',
  '2026-11-23',
  '2026-11-30',
  '2026-12-07',
  '2026-12-14',
]

export function makeWeeks(values: Partial<Omit<WeekPace, 'week_start'>>[] = []): WeekPace[] {
  return WEEK_STARTS.map((week_start, index) => ({
    week_start,
    movies: 0,
    episodes: 0,
    chapters: 0,
    hours: 0,
    ...values[index],
  }))
}

export function makeContinuing(overrides: Partial<ContinuingItem> = {}): ContinuingItem {
  return {
    entry_id: 'entry-1',
    title: 'Herbal Diaries',
    type: 'anime',
    cover_image: 'https://img.example/herbal.jpg',
    seasons: null,
    season: 'fall',
    year: 2026,
    current_progress: 10,
    progress_total: 12,
    progress_unit: 'episodes',
    available_episode: null,
    next_episode: null,
    ...overrides,
  }
}

export function makeHomeMe(overrides: Partial<HomeMeResponse> = {}): HomeMeResponse {
  return {
    continuing: [],
    pace: { weeks: makeWeeks() },
    library_titles: { anime: [], manga: [], game: [], series: [], movie: [] },
    library_external_ids: { anilist: { anime: [], manga: [] }, igdb: { game: [] }, trakt: { series: [], movie: [] } },
    ...overrides,
  }
}

export function makeForYouItems(): ForYouItem[] {
  return [
    {
      anime: makeAnime({ id: 7001, title: 'Night Ferry', title_english: 'Night Ferry' }),
      reason: { kind: 'rated_entry', entry_title: 'Monster', entry_rating: 9, genres: ['Mystery'] },
    },
    {
      anime: makeAnime({ id: 7002, title: 'Quiet Letters', title_english: 'Quiet Letters' }),
      reason: { kind: 'favorite_genres', genres: ['Romance', 'Drama'], score: 8.5 },
    },
    {
      anime: makeAnime({ id: 7003, title: 'Steel Garden', title_english: 'Steel Garden' }),
      reason: {
        kind: 'rated_entry',
        entry_title: 'Iron Saga',
        entry_rating: 8.5,
        genres: ['Sci-Fi', 'Action'],
      },
    },
  ]
}

export function makeForYou(overrides: Partial<ForYouResponse> = {}): ForYouResponse {
  return {
    status: 'ok',
    favorite_genres: ['Mystery', 'Romance', 'Drama'],
    items: makeForYouItems(),
    fetched_at: '2026-12-17T10:00:00Z',
    stale: false,
    ...overrides,
  }
}
