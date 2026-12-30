import { getStatusLabel } from './entry-labels'
import type { EntryStatus, EntryType, SortField, SortOrder } from '@/types'

// Filtros de la biblioteca en la dirección de la página. Un valor desconocido (un enlace
// viejo o escrito a mano) cae en el predeterminado en vez de llegar a la API.

export const ENTRY_TYPES: readonly EntryType[] = ['anime', 'manga', 'game', 'series', 'movie']

// El orden es el de las secciones de la biblioteca.
export const ENTRY_STATUSES: readonly EntryStatus[] = [
  'watching',
  'plan_to_watch',
  'completed',
  'on_hold',
  'dropped',
]

export function statusesFor(type: EntryType | null) {
  return type === 'movie'
    ? ENTRY_STATUSES.filter((status) => status !== 'watching' && status !== 'on_hold')
    : ENTRY_STATUSES
}

export const SECTION_LABELS: Record<EntryStatus, string> = {
  watching: 'En curso',
  plan_to_watch: 'Pendiente',
  completed: 'Completado',
  on_hold: 'Pausado',
  dropped: 'Abandonado',
}

export function sectionLabel(type: EntryType | null, status: EntryStatus) {
  return type === 'movie' ? getStatusLabel(type, status) : SECTION_LABELS[status]
}

const SORT_FIELDS: readonly SortField[] = ['created_at', 'updated_at', 'title', 'rating']

export interface LibraryParams {
  type: EntryType | null
  status: EntryStatus | null
  search: string
  sortBy: SortField
  sortOrder: SortOrder
  // La dirección trae un orden elegido: entonces también manda en «En curso» filtrado.
  hasExplicitSort: boolean
}

function oneOf<T extends string>(value: string | null, options: readonly T[]): T | null {
  return options.find((option) => option === value) ?? null
}

export function parseLibraryParams(params: URLSearchParams): LibraryParams {
  const type = oneOf(params.get('type'), ENTRY_TYPES)
  const sortBy = oneOf(params.get('sort_by'), SORT_FIELDS)
  return {
    type,
    status: oneOf(params.get('status'), statusesFor(type)),
    search: params.get('search')?.trim() ?? '',
    sortBy: sortBy ?? 'created_at',
    sortOrder: params.get('sort_order') === 'asc' ? 'asc' : 'desc',
    hasExplicitSort: sortBy !== null,
  }
}

// `null` o vacío quita el filtro. `page` es de la paginación anterior: se descarta.
export function withLibraryParams(
  current: URLSearchParams,
  changes: Record<string, string | null>
): URLSearchParams {
  const next = new URLSearchParams(current)
  next.delete('page')
  for (const [key, value] of Object.entries(changes)) {
    if (value) next.set(key, value)
    else next.delete(key)
  }
  return next
}
