// Contratos JSON de la API REST de GlyphLog (apps/api-rust), en snake_case tal
// como los serializa el backend.

export type EntryType = "anime" | "manga" | "game" | "series" | "movie";

/** Catálogo del que procede el id externo de una entrada. */
export type ExternalSource = "anilist" | "igdb" | "trakt";

export type EntryStatus =
  | "watching"
  | "completed"
  | "on_hold"
  | "dropped"
  | "plan_to_watch";

export type ProgressUnit =
  | "episodes"
  | "chapters"
  | "volumes"
  | "minutes"
  | "percentage"
  | "hours"
  | "views";

export type SortField = "created_at" | "title" | "rating";
export type SortOrder = "asc" | "desc";

/**
 * Temporada de una serie del catálogo, en orden y sin especiales.
 * `episodes` incluye los anunciados sin emitir; `aired` son los ya emitidos.
 */
export interface SeasonProgress {
  number: number;
  episodes: number;
  aired: number;
}

export interface EntryListItem {
  id: string;
  title: string;
  type: EntryType;
  status: EntryStatus;
  rating: number | null;
  cover_image: string | null;
  genres: string[] | null;
  progress_unit: ProgressUnit | null;
  progress_total: number | null;
  current_progress: number | null;
  /**
   * Temporadas de una serie del catálogo, en orden y sin especiales. `null` en
   * los demás tipos y en una serie sin estructura conocida. Opcional para que
   * una API anterior a las series siga encajando.
   */
  seasons?: SeasonProgress[] | null;
  created_at: string;
}

export interface Entry extends EntryListItem {
  user_id: string;
  year: number | null;
  notes: string | null;
  external_source?: ExternalSource | null;
  has_history: boolean;
  updated_at: string;
}

export interface EntryPage {
  entries: EntryListItem[];
  total: number;
  page: number;
  limit: number;
  total_pages: number;
}

export interface ListEntriesQuery {
  type?: EntryType;
  search?: string;
  sort_by?: SortField;
  sort_order?: SortOrder;
  page?: number;
  limit?: number;
}

export interface CreateEntryInput {
  title: string;
  type: EntryType;
  status: EntryStatus;
  rating?: number;
  year?: number;
  notes?: string;
  cover_image_url?: string;
  progress_total?: number;
}

/** Campos parciales de PUT /entries/{id}. `null` limpia el campo en el backend. */
export interface UpdateEntryInput {
  title?: string | null;
  type?: EntryType;
  status?: EntryStatus;
  rating?: number | null;
  year?: number | null;
  notes?: string | null;
  cover_image?: string | null;
  genres?: string[] | null;
  progress_total?: number | null;
  current_progress?: number | null;
}

export interface ProgressUpdateInput {
  new_value: number;
  note?: string;
  mark_completed?: boolean;
}

export interface TokenResponse {
  access_token: string;
  token_type: string;
}

export interface Profile {
  id: string;
  email: string;
  username: string | null;
  avatar_url: string;
  bio: string | null;
}

export interface SearchResult {
  title: string;
  year: number | null;
  cover_image: string | null;
  type: EntryType;
  source: string;
  progress_total: string | null;
  slug: string | null;
  genres: string[];
}

export interface SearchResponse {
  results: SearchResult[];
}

export interface GamePlaytime {
  title: string;
  playtime_hours: string | null;
}

export interface StatsOverview {
  total_entries: number;
  by_type: Record<string, number>;
  by_status: Record<string, number>;
  avg_rating: number;
  avg_rating_by_type: Record<string, number>;
  completion_rate: number;
  completion_rate_by_type: Record<string, number>;
  top_genres: [string, number][];
  rating_distribution: Record<string, number>;
  total_progress: Record<string, number>;
  entries_by_month: [string, number][];
  current_streak_days: number;
}
