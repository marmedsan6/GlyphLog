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

/**
 * Al arrancar: si hay cookie de sesión, recupera el token sin molestar.
 *
 * Devuelve el token o `null` si no había sesión. Un fallo de red no se distingue
 * de una sesión caducada a propósito: en los dos casos se pinta el acceso.
 */
export async function restoreSession(): Promise<string | null> {
  try {
    return await renewAccessToken()
  } catch {
    return null
  }
}
