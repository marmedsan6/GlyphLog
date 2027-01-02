import type { ListFilters, ListSummary } from '@/services/list.service'
import type { EntryType } from '@/types'
import { TYPE_LABELS } from './entry-labels'
import { getGenreLabel } from './genre-labels'
import { sectionLabel } from './library-params'

export const LIST_NAME_MAX_LENGTH = 60
export const MIN_RATINGS = [7, 8, 9, 10] as const

export const LIST_TYPE_LABELS: Record<EntryType, string> = { ...TYPE_LABELS, game: 'Juego' }

export function countWorks(total: number): string {
  return `${total} ${total === 1 ? 'obra' : 'obras'}`
}

/** «serie, en curso, drama, nota de 9 o más». */
export function describeFilters({ type, status, genre, min_rating }: ListFilters): string {
  const parts = [
    type && LIST_TYPE_LABELS[type].toLowerCase(),
    status && sectionLabel(type ?? null, status).toLowerCase(),
    genre && getGenreLabel(genre).toLowerCase(),
    min_rating && `nota de ${min_rating} o más`,
  ].filter(Boolean)
  return parts.join(', ') || 'toda tu colección'
}

export function describeList({ total, filters }: Pick<ListSummary, 'total' | 'filters'>): string {
  const works = countWorks(total)
  return filters ? `${works}. Se rellena sola: ${describeFilters(filters)}` : works
}
