import type { EntryStatus, EntryType } from '@/types'
import { getStatusLabel } from '@/utils/entry-labels'
import { getGenreLabel } from '@/utils/genre-labels'

const FIELD_LABELS: Record<string, string> = {
  status: 'Estado',
  rating: 'Nota',
  current_progress: 'Progreso',
  progress_total: 'Total',
  year: 'Año',
  genres: 'Géneros',
  notes: 'Notas',
}

export function getProposalFieldLabel(field: string): string {
  return FIELD_LABELS[field] ?? field
}

/** Valor de un campo de la propuesta tal como se lee en la tarjeta. */
export function formatProposalValue(type: EntryType, field: string, value: unknown): string {
  if (value === null || value === undefined || value === '') return 'vacío'
  if (Array.isArray(value)) {
    return value.length === 0 ? 'vacío' : value.map((item) => getGenreLabel(String(item))).join(', ')
  }
  if (type === 'movie' && field === 'current_progress') return Number(value) ? 'Vista' : 'Sin ver'
  if (field === 'status') return getStatusLabel(type, value as EntryStatus) ?? String(value)
  return String(value)
}
