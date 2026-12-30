import { airedCount, formatSeriesProgress, episodeLabel } from './series-progress'
import { getStatusLabel } from './entry-labels'
import type { EntryResponse } from '@/types'
import { FIXED_PROGRESS_UNIT } from '@/components/shared/entry-form/entry-form-schema'
import type { EntryStatus, EntryType, ProgressUnit, ReleaseStatus } from '@/types'

// Reglas de presentación del seguimiento. Las reglas de estado (completar, pasar a
// «En curso») las aplica la API: aquí solo se decide qué enseñar y qué valor pedir.

export interface ProgressSource {
  seasons?: EntryResponse['seasons']
  type: EntryType
  status: EntryStatus
  progress_unit?: ProgressUnit | null
  progress_total?: number | null
  current_progress?: number | null
  release_status?: ReleaseStatus | null
}

export type NextStep =
  | { kind: 'advance'; value: number; label: string }
  | { kind: 'complete'; label: string }
  | { kind: 'up-to-date'; label: string }
  | { kind: 'completed'; label: string }

const GAME_STEP = 0.5

const SHORT_UNITS: Record<ProgressUnit, string> = {
  episodes: 'ep.',
  chapters: 'cap.',
  volumes: 'vol.',
  minutes: 'min',
  percentage: '%',
  hours: 'h',
  views: 'vistas',
}

const amountFormat = new Intl.NumberFormat('es-ES', {
  maximumFractionDigits: 2,
  useGrouping: false,
})

export function getProgressUnit(
  entry: Pick<ProgressSource, 'type' | 'progress_unit'>
): ProgressUnit {
  return entry.progress_unit ?? FIXED_PROGRESS_UNIT[entry.type] ?? 'episodes'
}

// 14.5 → «14,5».
export function formatAmount(value: number): string {
  return amountFormat.format(value)
}

export function formatShortProgress(entry: ProgressSource): string {
  if (entry.type === 'movie') return getStatusLabel(entry.type, entry.status)
  if (entry.type === 'series')
    return formatSeriesProgress(entry.current_progress ?? 0, entry.seasons)
  if (!FIXED_PROGRESS_UNIT[entry.type] && !entry.progress_unit)
    return formatAmount(entry.current_progress ?? 0)
  const current = formatAmount(entry.current_progress ?? 0)
  const total = entry.progress_total ? ` / ${formatAmount(entry.progress_total)}` : ''
  return `${current}${total} ${SHORT_UNITS[getProgressUnit(entry)]}`
}

// Sin total no hay proporción. Un juego puede pasar de su estimación: la barra se queda llena.
export function getProgressPercent(entry: ProgressSource): number | null {
  if (entry.type === 'movie' || !entry.progress_total || entry.progress_total <= 0) return null
  const ratio = ((entry.current_progress ?? 0) / entry.progress_total) * 100
  return Math.min(100, Math.max(0, ratio))
}

export function isAtTotal(entry: ProgressSource): boolean {
  return !!entry.progress_total && (entry.current_progress ?? 0) >= entry.progress_total
}

export function isUpToDate(entry: ProgressSource): boolean {
  const aired = airedCount(entry.seasons)
  if (entry.type === 'series' && aired != null) {
    return (
      entry.status !== 'completed' &&
      (entry.current_progress ?? 0) >= aired &&
      (entry.release_status === 'ongoing' ||
        !!entry.seasons?.some((s) => !s.episodes || s.aired < s.episodes))
    )
  }
  return entry.type !== 'movie' && entry.release_status === 'ongoing' && isAtTotal(entry)
}

export function getNextStep(entry: ProgressSource): NextStep {
  if (entry.status === 'completed') return { kind: 'completed', label: 'Completado' }

  if (entry.type === 'movie') return { kind: 'complete', label: 'Marcar como vista' }
  const current = entry.current_progress ?? 0
  const aired = airedCount(entry.seasons)
  if (entry.type === 'series' && aired != null) {
    if (isUpToDate(entry)) return { kind: 'up-to-date', label: 'Al día' }
    if (current >= aired) return { kind: 'complete', label: 'Marcar como completada' }
    const value = current + 1
    return { kind: 'advance', value, label: `Visto ${episodeLabel(value, entry.seasons)}` }
  }
  if (getProgressUnit(entry) === 'hours') {
    const value = Math.round((current + GAME_STEP) * 100) / 100
    return { kind: 'advance', value, label: `+${formatAmount(GAME_STEP)} h` }
  }

  if (entry.type !== 'game' && isAtTotal(entry)) {
    return entry.release_status === 'ongoing'
      ? { kind: 'up-to-date', label: 'Al día' }
      : { kind: 'complete', label: 'Marcar como completada' }
  }

  const value = Math.floor(current) + 1
  const verb = entry.type === 'manga' ? 'Leído el' : 'Visto el'
  return { kind: 'advance', value, label: `${verb} ${value}` }
}

export function getPreviousValue(entry: ProgressSource): number {
  const step = getProgressUnit(entry) === 'hours' ? GAME_STEP : 1
  return Math.max(0, Math.round(((entry.current_progress ?? 0) - step) * 100) / 100)
}

export type ParsedNumber = { value: number } | { error: string }

// Acepta coma decimal. Anime y manga van por enteros y no pasan del total.
export function parseProgressInput(raw: string, entry: ProgressSource): ParsedNumber {
  const text = raw.trim().replace(',', '.')
  if (text === '' || !/^\d*\.?\d*$/.test(text) || text === '.') {
    return { error: 'Escribe un número' }
  }
  const value = Number(text)
  if (getProgressUnit(entry) === 'hours') {
    if ((text.split('.')[1]?.length ?? 0) > 2) return { error: 'Máximo dos decimales' }
  } else if (!Number.isInteger(value)) {
    return { error: 'Solo números enteros' }
  }
  const aired = airedCount(entry.seasons)
  if (entry.type === 'series' && aired != null) {
    return value > aired ? { error: 'Ese episodio todavía no se ha emitido.' } : { value }
  }
  if (entry.type !== 'game' && entry.progress_total != null && value > entry.progress_total) {
    return { error: `No puede superar ${formatAmount(entry.progress_total)}` }
  }
  return { value }
}

export function parseRatingInput(raw: string): ParsedNumber {
  const text = raw.trim().replace(',', '.')
  const value = Number(text)
  if (!/^\d{1,2}(\.\d)?$/.test(text) || value < 1 || value > 10) {
    return { error: 'La nota va de 1 a 10, con un decimal como mucho' }
  }
  return { value }
}
