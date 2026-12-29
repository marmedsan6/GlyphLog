// Gestión del token de acceso.
//
// Decisión de seguridad (ADR-033, que sustituye a ADR-004): el token vive solo
// en memoria. Antes se guardaba en `sessionStorage`, donde cualquier XSS podía
// leerlo y sobrevivía a una recarga; ahora un F5 lo pierde, pero se recupera
// pidiendo uno nuevo con la cookie de refresco `HttpOnly`, que el JavaScript no
// puede leer. La sesión aguanta 90 días sin volver a escribir la contraseña.
//
// NUNCA guardar aquí nada más que el token de acceso.

let accessToken: string | null = null

export function getAccessToken(): string | null {
  return accessToken
}

export function setAccessToken(token: string): void {
  accessToken = token
}

export function clearAccessToken(): void {
  accessToken = null
}
