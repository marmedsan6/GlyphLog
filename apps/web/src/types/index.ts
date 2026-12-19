// Tipos del dominio de GlyphLog.
//
// NOTA SOBRE AUTOGENERACIÓN:
// Los tipos que provienen directamente de la API (responses y JSON bodies)
// se importan desde ./api, un archivo generado automáticamente por
// openapi-typescript a partir de /openapi.json del backend.
//
// Para regenerar los tipos:
//   pnpm --filter web generate-types
//
// Los tipos de formularios que incluyen objetos File (ej. EntryCreate)
// se mantienen manuales porque OpenAPI no representa correctamente los
// campos de tipo archivo en el cliente TypeScript.

import type { components } from './api'

// ── Tipos autogenerados desde la API ──────────────────────────────────────────

export type EntryType = components['schemas']['EntryType']
export type EntryStatus = components['schemas']['EntryStatus']
export type ProgressUnit = components['schemas']['ProgressUnit']

// Temporada de emisión de AniList y origen del id externo. Solo existen en la API
// Rust, así que se añaden a mano sobre los tipos generados desde FastAPI.
export type AnimeSeason = 'winter' | 'spring' | 'summer' | 'fall'
export type ExternalSource = 'anilist' | 'igdb'

export type EntryResponse = components['schemas']['EntryResponse'] & {
  season: AnimeSeason | null
  external_source: ExternalSource | null
  external_id: string | null
}
export type EntryListItem = components['schemas']['EntryListItem']
export type PaginatedEntryResponse = components['schemas']['PaginatedEntryResponse']
export type SortField = components['schemas']['SortField']
export type SortOrder = components['schemas']['SortOrder']
export type ExternalSearchResult = components['schemas']['ExternalSearchResult'] & {
  season: AnimeSeason | null
  external_id: string | null
}
export type ExternalSearchResponse = { results: ExternalSearchResult[] }
export type GamePlaytimeResponse = components['schemas']['GamePlaytimeResponse']

export type User = components['schemas']['UserResponse']

export type UserProfileResponse = components['schemas']['UserProfileResponse']
export type UserProfileUpdate = components['schemas']['UserProfileUpdate']
export type AvatarUploadResponse = components['schemas']['AvatarUploadResponse']

export type LoginRequest = components['schemas']['LoginRequest']
export type LoginResponse = components['schemas']['TokenResponse']

export type RegisterRequest = components['schemas']['UserCreate']
export type RegisterResponse = components['schemas']['RegisterResponse']

export type ApiError = {
  detail: string
}

// ── Tipos manuales (formularios con archivos u objetos no representables) ─────

export interface EntryCreate {
  title: string
  type: EntryType
  status: EntryStatus
  rating?: number | null
  year?: number | null
  notes?: string | null
  progress_unit?: ProgressUnit | null
  progress_total?: number | null
  cover_image?: File | string | null
  season?: AnimeSeason | null
  external_source?: ExternalSource | null
  external_id?: string | null
}

// Entry es un alias de la respuesta de la API para uso interno del frontend.
export type Entry = EntryResponse

// Datos del formulario de edición de una entrada.
// Los campos rating/year se mantienen como string para manejar inputs vacíos,
// igual que en el formulario de creación.
// cover_image:
//   - undefined: no se quiere cambiar la imagen actual
//   - null: se quiere eliminar la imagen actual
//   - File: se quiere subir una nueva imagen mediante POST /entries/{id}/cover
export interface EntryUpdateFormData {
  title: string
  type: EntryType
  status: EntryStatus
  rating: string | null
  year: string | null
  notes: string | null
  progress_total: string | null
  cover_image?: File | null
  // undefined: no se envía; null: borra la temporada.
  season?: AnimeSeason | null
}
