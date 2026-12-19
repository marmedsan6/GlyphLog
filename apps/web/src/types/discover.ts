// Respuestas de /api/v1/discover/{anime-season,manga,games}. Estos endpoints solo
// existen en la API Rust (discover_service.rs), así que se tipan a mano.

import type { AnimeSeason } from '@/types'

export type SeasonPeriod = 'current' | 'next'
export type MangaList = 'trending' | 'new'
export type GameWindow = 'month' | 'quarter'

export interface DiscoverNextEpisode {
  number: number
  airing_at: string
}

export interface DiscoverAnimeItem {
  id: number
  title: string
  title_english: string | null
  title_romaji: string | null
  cover_url: string | null
  cover_color: string | null
  score: number | null
  popularity: number
  episodes: number | null
  studio: string | null
  genres: string[]
  season: AnimeSeason | null
  season_year: number | null
  status: string | null
  next_episode: DiscoverNextEpisode | null
}

export interface DiscoverMangaItem {
  id: number
  title: string
  title_english: string | null
  title_romaji: string | null
  cover_url: string | null
  cover_color: string | null
  score: number | null
  genres: string[]
  chapters: number | null
  year: number | null
}

export interface DiscoverGameItem {
  id: number
  title: string
  slug: string | null
  cover_url: string | null
  release_date: string | null
  year: number | null
  platforms: string[]
  hypes: number
  genres: string[]
}

export interface GenreCount {
  name: string
  count: number
}

export interface AnimeSeasonStats {
  sample_size: number
  genres: GenreCount[]
  top_rated: DiscoverAnimeItem[]
}

export interface AnimeSeasonResponse {
  period: SeasonPeriod
  season: AnimeSeason
  year: number
  total: number
  items: DiscoverAnimeItem[]
  stats: AnimeSeasonStats | null
  fetched_at: string
  stale: boolean
}

export interface MangaResponse {
  list: MangaList
  items: DiscoverMangaItem[]
  fetched_at: string
  stale: boolean
}

export interface GamesResponse {
  window: GameWindow
  from: string
  to: string
  items: DiscoverGameItem[]
  fetched_at: string
  stale: boolean
}
