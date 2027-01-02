import { isAxiosError } from 'axios'

interface ValidationErrorDetail {
  loc: (string | number)[]
  msg: string
  type: string
}

interface ApiErrorResponse {
  detail?: string | ValidationErrorDetail[]
}

/**
 * Extrae un mensaje legible de un error de API.
 *
 * Soporta dos formatos de respuesta 422 de FastAPI:
 * - { detail: string }
 * - { detail: [{ msg: string, ... }] }
 *
 * Fallback a un mensaje genérico si no se puede determinar la causa.
 */
export function getApiErrorMessage(err: unknown, fallback?: string): string {
  if (isAxiosError(err) && err.response) {
    const data = err.response.data as ApiErrorResponse

    if (typeof data.detail === 'string') {
      return data.detail
    }

    if (Array.isArray(data.detail)) {
      const messages = data.detail
        .filter((item): item is ValidationErrorDetail => typeof item?.msg === 'string')
        .map((item) => item.msg)

      if (messages.length > 0) {
        return messages.join('; ')
      }
    }
  }

  if (err instanceof Error) {
    return err.message
  }

  return fallback ?? 'Error inesperado. Inténtalo de nuevo.'
}

// Sin respuesta, axios solo dice «Network Error».
export function getSaveErrorMessage(err: unknown): string {
  if (isAxiosError(err) && !err.response) return 'No hay conexión con el servidor.'
  return getApiErrorMessage(err)
}

/**
 * Determina si un error de API es un conflicto 409.
 */
export function isConflictError(err: unknown): boolean {
  return isAxiosError(err) && err.response?.status === 409
}

export function isRateLimitError(err: unknown): boolean {
  return isAxiosError(err) && err.response?.status === 429
}

/** La API identifica con un código los errores que la web trata aparte. */
export function hasErrorCode(error: unknown, code: string): boolean {
  const data: unknown = isAxiosError(error) ? error.response?.data : error
  return typeof data === 'object' && data !== null && 'code' in data && data.code === code
}

export function isGlyphAiPaused(error: unknown): boolean {
  return hasErrorCode(error, 'glyphai_paused')
}
