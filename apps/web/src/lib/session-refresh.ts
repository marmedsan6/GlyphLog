import { isAxiosError } from 'axios'
import { setAccessToken } from '@/lib/auth-token'
import { refreshAccessToken } from '@/services/auth.service'

// Renovación silenciosa del token de acceso (RF-5 de SPEC-app-movil.md).
//
// El servidor rota el token de refresco en cada uso y, si ve dos usos del mismo
// token separados por más de la ventana de gracia, cierra la sesión entera por
// seguridad. Por eso aquí la renovación se deduplica: si cinco peticiones
// reciben un 401 a la vez, solo una llama al servidor y el resto espera la misma
// promesa (EC-2).

let inFlight: Promise<string> | null = null

/** Pide un token nuevo. Varias llamadas a la vez comparten la misma petición. */
export function renewAccessToken(): Promise<string> {
  if (!inFlight) {
    inFlight = refreshAccessToken()
      .then((token) => {
        setAccessToken(token)
        return token
      })
      .finally(() => {
        inFlight = null
      })
  }
  return inFlight
}

export type RestoredSession =
  | { state: 'open'; token: string }
  | { state: 'closed' }
  // Sin respuesta útil del servidor: no se sabe si la sesión sigue abierta.
  | { state: 'unreachable' }

/** Al arrancar: si hay cookie de sesión, recupera el token sin molestar. */
export async function restoreSession(): Promise<RestoredSession> {
  try {
    return { state: 'open', token: await renewAccessToken() }
  } catch (error) {
    const unreachable = isAxiosError(error) && (error.response?.status ?? 500) >= 500
    return { state: unreachable ? 'unreachable' : 'closed' }
  }
}
