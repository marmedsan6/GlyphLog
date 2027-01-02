import axios, { type AxiosError, type InternalAxiosRequestConfig } from 'axios'
import { env } from '@/lib/env'
import { getAccessToken } from '@/lib/auth-token'
import { rememberReturnTo } from '@/lib/return-to'
import { renewAccessToken } from '@/lib/session-refresh'
import { clearSession } from '@/lib/session'

// Instancia única de Axios para toda la app.
// NUNCA usar axios directamente en componentes, hooks o servicios.
// Toda llamada HTTP pasa por este cliente.
export const apiClient = axios.create({
  baseURL: env.apiUrl,
  // Entrar, registrarse y entrar con Google abren la sesión con una cookie de
  // refresco. Si la web y la API están en orígenes distintos (desarrollo), el
  // navegador solo la guarda cuando la petición lleva credenciales; con el
  // token en `Authorization` no estorba en ninguna otra llamada.
  withCredentials: true,
  headers: {
    'Content-Type': 'application/json',
  },
})

// Flag de protección contra redirecciones concurrentes cuando múltiples
// requests devuelven 401 a la vez (race condition). Sin esto, cada request
// 401 intentaría limpiar la sesión y cambiar window.location, causando
// parpadeos y logs duplicados en la consola.
let isRedirectingToLogin = false

// Interceptor de request: adjunta el token de acceso si existe en memoria.
apiClient.interceptors.request.use((config) => {
  const token = getAccessToken()
  if (token) {
    config.headers.Authorization = `Bearer ${token}`
  }
  return config
})

/** Marca de que esta petición ya se reintentó una vez tras renovar el token. */
interface RetriableConfig extends InternalAxiosRequestConfig {
  _renewed?: boolean
}

// Interceptor de respuesta: manejo centralizado de errores HTTP.
//
// Un 401 ya no cierra la sesión a la primera: puede ser solo que el token corto
// haya caducado mientras la cookie de refresco sigue viva. Se pide uno nuevo y
// se reintenta la petición una vez. Solo si eso falla se borra la sesión y se
// manda a la persona a entrar de nuevo.
apiClient.interceptors.response.use(
  (response) => response,
  async (error: AxiosError) => {
    const config = error.config as RetriableConfig | undefined
    if (error.response?.status !== 401 || !config) {
      return Promise.reject(error)
    }

    const requestUrl = config.url ?? ''
    // Entrar, registrarse, renovar y cerrar sesión no se reintentan: su 401 es
    // la respuesta buena (credenciales malas o sesión caducada de verdad).
    const isAuthRequest = ['/auth/login', '/auth/register', '/auth/refresh', '/auth/logout'].some(
      (path) => requestUrl.includes(path)
    )
    if (isAuthRequest) {
      return Promise.reject(error)
    }

    if (!config._renewed) {
      config._renewed = true
      try {
        const token = await renewAccessToken()
        config.headers.set('Authorization', `Bearer ${token}`)
        return await apiClient.request(config)
      } catch {
        // Sin renovación posible: se cierra abajo.
      }
    }

    if (!isRedirectingToLogin) {
      isRedirectingToLogin = true
      // Defensa en profundidad: si el servidor devuelve 401 y no queda sesión
      // que renovar, se limpia el token y la caché para que los datos de una
      // cuenta previa no lleguen a la siguiente.
      clearSession()
      // La vuelta de Google ocurre en /login, pero la vinculación empezó en el perfil.
      rememberReturnTo(
        requestUrl === '/users/me/google' ? { pathname: '/profile', search: '?tab=ajustes' } : window.location
      )
      // El aviso de sesión caducada lo pinta LoginPage a partir del query param.
      window.location.href = '/login?sessionExpired=1'
    }
    return Promise.reject(error)
  }
)
