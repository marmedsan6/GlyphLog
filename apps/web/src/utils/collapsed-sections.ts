import { ENTRY_STATUSES } from './library-params'
import type { EntryStatus } from '@/types'

export const COLLAPSED_SECTIONS_KEY = 'glyphlog:collapsed-sections'

// El almacenamiento puede estar lleno, bloqueado o tener basura: entonces todo va abierto.
export function readCollapsedSections(): EntryStatus[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(COLLAPSED_SECTIONS_KEY) ?? '[]')
    if (!Array.isArray(stored)) return []
    return ENTRY_STATUSES.filter((status) => stored.includes(status))
  } catch {
    return []
  }
}

export function writeCollapsedSections(statuses: EntryStatus[]): void {
  try {
    localStorage.setItem(COLLAPSED_SECTIONS_KEY, JSON.stringify(statuses))
  } catch {
    // Sin almacenamiento el plegado solo dura mientras la página siga abierta.
  }
}
