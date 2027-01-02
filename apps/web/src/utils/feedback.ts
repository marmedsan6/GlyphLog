import type { FeedbackKind } from '@/services/feedback.service'

export const FEEDBACK_LABELS: Record<FeedbackKind, string> = {
  missing: 'Me falta algo',
  bug: 'Algo falla',
  other: 'Otra cosa',
}

// Abre el formulario ya en «Algo falla».
export const BUG_PARAM = { name: 'tipo', value: 'fallo' }
export const REPORT_BUG_PATH = `/feedback?${BUG_PARAM.name}=${BUG_PARAM.value}`

/** Estado de la navegación al formulario: la página desde la que se abre, sin la búsqueda. */
export function originState(pathname: string): { from: string } {
  return { from: pathname }
}

export function readOrigin(state: unknown): string | null {
  return typeof state === 'object' &&
    state !== null &&
    'from' in state &&
    typeof state.from === 'string'
    ? state.from
    : null
}
