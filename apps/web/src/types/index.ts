// Tipos del dominio de GlyphLog.
//
// NOTA SOBRE AUTOGENERACIÓN:
// Los tipos que provienen directamente de la API (responses y JSON bodies)
// se importan desde ./api, un archivo generado automáticamente por
// openapi-typescript a partir de openapi.json, generado por la API Rust.
//
// Para regenerar los tipos:
//   pnpm --filter web generate:types (solo TypeScript) o generate-types (también el contrato)
//
// Los tipos de formularios que incluyen objetos File (ej. EntryCreate)
// se mantienen manuales porque OpenAPI no representa correctamente los
// campos de tipo archivo en el cliente TypeScript.

import type { components } from './api'

// ── Tipos autogenerados desde la API ──────────────────────────────────────────

export type EntryType = components['schemas']['EntryType']
export type EntryStatus = components['schemas']['EntryStatus']
export type ProgressUnit = components['schemas']['ProgressUnit']
export type ReleaseStatus = components['schemas']['ReleaseStatus']

export type AnimeSeason = components['schemas']['AnimeSeason']
export type ExternalSource = components['schemas']['ExternalSource']
export type EntryResponse = components['schemas']['EntryResponse']
// Las tarjetas también admiten entradas parciales sin géneros ni seguimiento.
// La respuesta HTTP completa conserva estos campos obligatorios en api.d.ts.
type ListItem = components['schemas']['EntryListItem']
type OptionalDetails =
  | 'seasons'
  | 'genres'
  | 'progress_unit'
  | 'progress_total'
  | 'current_progress'
export type EntryListItem = Omit<ListItem, OptionalDetails> &
  Partial<Pick<ListItem, OptionalDetails>>
export type PaginatedEntryResponse = Omit<
  components['schemas']['PaginatedEntryResponse'],
  'entries'
> & {
  entries: EntryListItem[]
}
export type SortField = components['schemas']['SortField']
export type SortOrder = components['schemas']['SortOrder']
export type ExternalSearchResult = components['schemas']['ExternalSearchResult']
export type ExternalSearchResponse = components['schemas']['ExternalSearchResponse']
export type GamePlaytimeResponse = components['schemas']['GamePlaytimeResponse']

export type EntryDetails = components['schemas']['EntryDetails']
export type Attribution = components['schemas']['Attribution']
export type DetailSource = components['schemas']['DetailSource']
export type ExternalRating = components['schemas']['ExternalRating']
export type RelatedItem = components['schemas']['RelatedItem']

export type User = components['schemas']['UserResponse']

export type UserProfileResponse = components['schemas']['UserProfileResponse']
export type UserProfileUpdate = components['schemas']['UserProfileUpdate']
export type AvatarUploadResponse = components['schemas']['AvatarUploadResponse']

export type LoginRequest = components['schemas']['LoginRequest']
export type LoginResponse = components['schemas']['TokenResponse']

export type RegisterRequest = components['schemas']['UserCreate']
export type RegisterResponse = components['schemas']['RegisterResponse']

export type ApiError = components['schemas']['ErrorBody']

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

export type EntryUpdateBody = components['schemas']['EntryUpdate']

// Datos de «Corregir datos»: solo se envían los campos que cambian.
// cover_image:
//   - undefined: no se quiere cambiar la imagen actual
//   - null: se quiere eliminar la imagen actual
//   - File: se quiere subir una nueva imagen mediante POST /entries/{id}/cover
export type EntryCorrection = Pick<
  EntryUpdateBody,
  'title' | 'type' | 'year' | 'season' | 'progress_total'
> & {
  cover_image?: File | null
}
