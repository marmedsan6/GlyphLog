import axios from 'axios'
import { apiClient } from '@/lib/api-client'
import { env } from '@/lib/env'
import type { LoginRequest, LoginResponse, RegisterRequest, RegisterResponse } from '@/types'

// Estos dos endpoints van por su propio cliente por dos motivos: la cookie de
// refresco viaja aunque la API esté en otro origen (`withCredentials`) y no
// pasan por el interceptor de 401, que si no intentaría renovar al renovar.
const authClient = axios.create({ baseURL: env.apiUrl, withCredentials: true })

/** Lo que se espera como mucho la renovación del token al arrancar. */
const REFRESH_TIMEOUT_MS = 5000

export async function registerUser(data: RegisterRequest): Promise<RegisterResponse> {
  const response = await apiClient.post<RegisterResponse>('/auth/register', data)
  return response.data
}

export async function loginUser(data: LoginRequest): Promise<LoginResponse> {
  const response = await apiClient.post<LoginResponse>('/auth/login', data)
  return response.data
}

// El backend devuelve RegisterResponse (no TokenResponse) para mantener un
// único contrato de respuesta de autenticación. Esto simplifica el manejo en
// el frontend: login y register exponen la misma forma { user, access_token }.
export async function loginWithGoogle(idToken: string): Promise<RegisterResponse> {
  const response = await apiClient.post<RegisterResponse>('/auth/google', {
    id_token: idToken,
  })
  return response.data
}

/**
 * Pide un token de acceso nuevo usando la cookie de refresco.
 *
 * El servidor rota el token en cada llamada, así que esta petición no se puede
 * duplicar: quien la llama deduplica (ver `lib/session-refresh.ts`).
 */
export async function refreshAccessToken(): Promise<string> {
  // Con plazo: al arrancar la app se espera esta respuesta antes de pintar, así
  // que una red que no contesta no puede dejar la pantalla en blanco.
  const response = await authClient.post<{ access_token: string }>('/auth/refresh', undefined, {
    timeout: REFRESH_TIMEOUT_MS,
  })
  return response.data.access_token
}

/** Cierra la sesión en el servidor: la cookie deja de valer aunque se copie. */
export async function logoutSession(): Promise<void> {
  await authClient.post('/auth/logout')
}

export async function unlinkGoogle(): Promise<void> {
  await apiClient.delete('/users/me/google')
}

export async function linkGoogle(idToken: string): Promise<void> {
  await apiClient.post('/users/me/google', { id_token: idToken })
}
