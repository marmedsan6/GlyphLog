import { create } from 'zustand'
import { setAccessToken } from '@/lib/auth-token'
import { exitSavesSettled } from '@/lib/exit-saves'
import { clearSession } from '@/lib/session'
import { logoutSession } from '@/services/auth.service'

/**
 * Store global de autenticación con Zustand.
 *
 * ¿Por qué Zustand en lugar de Context + useState?
 * - Elimina re-renders innecesarios de todo el árbol cuando cambia el auth state.
 * - No requiere envolver la app en un Provider adicional.
 * - API más simple para estado global compartido entre componentes no relacionados.
 * - Facilita escalar a más slices de estado global en el futuro (UI, colección, etc.).
 *
 * El token de acceso vive en memoria (ADR-033): al arrancar, la app lo recupera
 * con la cookie de refresco `HttpOnly` antes de pintar (ver main.tsx).
 */
export interface AuthState {
  isAuthenticated: boolean
  login: (token: string) => void
  logout: () => void
}

export const useAuthStore = create<AuthState>((set) => ({
  // Arranca sin token: main.tsx pregunta por la cookie antes de renderizar y,
  // si hay sesión, entra por `login` sin que se vea la pantalla de acceso.
  isAuthenticated: false,

  login: (token: string) => {
    setAccessToken(token)
    set({ isAuthenticated: true })
  },

  logout: () => {
    // `clearSession` manda lo que quedara por guardar, y va con el token de esta
    // sesión: el servidor no la cierra hasta que eso ha llegado.
    clearSession()
    // La cookie deja de valer aunque alguien la copie. Si la red falla, la sesión
    // local se cierra igual.
    void exitSavesSettled()
      .then(logoutSession)
      .catch(() => undefined)
    set({ isAuthenticated: false })
  },
}))
