// Respuestas de /api/v1/home/{me,for-you}. Estos endpoints solo existen en la API Rust
// (home_service.rs y for_you.rs), así que se tipan a mano.

import type { AnimeSeason, EntryType, ProgressUnit } from '@/types'
import type { DiscoverAnimeItem, DiscoverNextEpisode } from '@/types/discover'

export interface ContinuingItem {
  entry_id: string
  title: string
  type: EntryType
  cover_image: string | null
  season: AnimeSeason | null
  year: number | null
  current_progress: number | null
  progress_total: number | null
  progress_unit: ProgressUnit | null
  available_episode: number | null
  next_episode: DiscoverNextEpisode | null
}

export interface WeekPace {
  // Lunes de la semana, «2026-12-07».
  week_start: string
  episodes: number
  chapters: number
  hours: number
}

// Títulos de las entradas sin id externo, tal como están guardados.
export interface LibraryTitles {
  anime: string[]
  manga: string[]
  game: string[]
}

// Ids externos guardados, como texto.
export interface LibraryExternalIds {
  anilist: { anime: string[]; manga: string[] }
  igdb: { game: string[] }
}

export interface HomeMeResponse {
  continuing: ContinuingItem[]
  pace: { weeks: WeekPace[] }
  library_titles: LibraryTitles
  library_external_ids: LibraryExternalIds
}

export interface RatedEntryReason {
  kind: 'rated_entry'
  entry_title: string
  entry_rating: number
  genres: string[]
}

export interface FavoriteGenresReason {
  kind: 'favorite_genres'
  genres: string[]
  score: number
}

export type ForYouReason = RatedEntryReason | FavoriteGenresReason

export interface ForYouItem {
  anime: DiscoverAnimeItem
  reason: ForYouReason
}

export interface ForYouResponse {
  status: 'ok' | 'not_enough_data'
  favorite_genres: string[]
  items: ForYouItem[]
  fetched_at: string
  stale: boolean
}
