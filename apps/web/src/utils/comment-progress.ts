import type { Comment, CommentBlocker } from '@/services/community.service'
import type { EntryType, ProgressUnit } from '@/types'
import { formatAmount } from './tracking'

const UNITS: Record<ProgressUnit, [one: string, many: string]> = {
  episodes: ['episodio', 'episodios'],
  chapters: ['capítulo', 'capítulos'],
  volumes: ['tomo', 'tomos'],
  hours: ['hora', 'horas'],
  minutes: ['minuto', 'minutos'],
  percentage: ['%', '%'],
  views: ['vez', 'veces'],
}

function count(value: number, unit: ProgressUnit): string {
  return `${formatAmount(value)} ${UNITS[unit][value === 1 ? 0 : 1]}`
}

/** Cuánto llevaba quien comenta cuando lo escribió. */
export function reachedLabel(
  comment: Pick<Comment, 'progress' | 'progress_unit'>,
  type: EntryType
): string {
  if (type === 'movie') return 'Vista'
  // Se puede dar por terminada sin haber apuntado el progreso.
  if (!comment.progress || !comment.progress_unit) return 'La ha terminado'
  return count(comment.progress, comment.progress_unit)
}

export function missingProgressText(
  { minimum, missing, unit }: CommentBlocker,
  type: EntryType
): { title: string; detail: string | null } {
  if (type === 'movie')
    return { title: 'Podrás comentar cuando la marques como vista', detail: null }
  if (minimum == null || missing == null || unit == null)
    return { title: 'Podrás comentar cuando la termines', detail: null }
  return {
    title: `Te ${missing === 1 ? 'falta' : 'faltan'} ${count(missing, unit)} para comentar`,
    detail: `Comenta quien lleva al menos ${count(minimum, unit)}.`,
  }
}
