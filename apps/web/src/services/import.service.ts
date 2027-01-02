import type { EntryType } from '@/types'
/**
 * Servicio de importación inteligente de listas con Claude.
 */

import { apiClient } from '@/lib/api-client'
import { getApiErrorMessage } from '@/utils/api-errors'

export type ImportSource = 'mal' | 'anilist' | 'kitsu' | 'steam' | 'text'

export interface ParsedEntry {
  title: string
  type: EntryType
  status: 'watching' | 'completed' | 'on_hold' | 'dropped' | 'plan_to_watch'
  rating: number | null
  current_progress: number | null
  progress_total: number | null
  year: number | null
  notes: string | null
  confidence: number
  anilist_id?: string | null
}

export interface ImportParseRequest {
  source: ImportSource
  content: string
}

export interface ImportParseResponse {
  entries: ParsedEntry[]
  warnings: string[]
}

export interface ImportExecuteRequest {
  entries: ParsedEntry[]
}

export interface ImportError {
  title: string
  error: string
}

export interface ImportExecuteResponse {
  created: number
  skipped: number
  errors: ImportError[]
}

/**
 * Parsea una lista de importación con Claude.
 */
export async function parseImport(
  request: ImportParseRequest
): Promise<ImportParseResponse> {
  const response = await apiClient.post<ImportParseResponse>('/import/parse', request)
  return response.data
}

/** Entradas que la API admite en cada petición. */
const EXECUTE_BATCH = 500

/**
 * Guarda las entradas en tandas. Si falla una después de la primera, lo anterior ya está
 * guardado: se devuelve el recuento con el motivo en vez de dar por fallido todo.
 */
export async function executeImport({
  entries,
}: ImportExecuteRequest): Promise<ImportExecuteResponse> {
  const total: ImportExecuteResponse = { created: 0, skipped: 0, errors: [] }
  for (let start = 0; start < entries.length; start += EXECUTE_BATCH) {
    const batch = entries.slice(start, start + EXECUTE_BATCH)
    try {
      const { data } = await apiClient.post<ImportExecuteResponse>('/import/execute', {
        entries: batch,
      })
      total.created += data.created
      total.skipped += data.skipped
      total.errors.push(...data.errors)
    } catch (error) {
      if (start === 0) throw error
      const reason = getApiErrorMessage(error)
      const missing = entries.slice(start)
      // Delante: el aviso enseña el primer motivo, y este es el que explica el corte.
      total.errors.unshift(...missing.map(({ title }) => ({ title, error: reason })))
      break
    }
  }
  return total
}
