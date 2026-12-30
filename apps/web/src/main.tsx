import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
// Fuentes self-host (Fontsource) — sin dependencia de CDN. M PLUS 1 se declara en index.css.
import '@fontsource-variable/inter'
import { App } from './App'
import { queryClient } from './lib/query-client'
import { persistQueryCache, restoreQueryCache } from './lib/query-persist'
import { registerServiceWorker } from './lib/service-worker'
import { restoreSession } from './lib/session-refresh'
import { useAuthStore } from './stores/auth.store'

const rootElement = document.getElementById('root')

if (!rootElement) {
  throw new Error('[GlyphLog] No se encontró el elemento #root en el DOM. Verifica index.html.')
}

// El token de acceso vive solo en memoria (ADR-033), así que una recarga lo
// pierde. Antes de pintar se pregunta por la cookie de refresco `HttpOnly`: si
// sigue valiendo, se entra sin pasar por la pantalla de acceso. Es una petición
// corta; si falla (no había sesión o no hay red), la app arranca como invitada.
//
// El contenedor llega ya comprobado: el estrechamiento de `rootElement` no
// viaja al cuerpo de una función.
async function bootstrap(root: HTMLElement): Promise<void> {
  const token = await restoreSession()
  if (token) {
    useAuthStore.getState().login(token)
  }

  // Después de la sesión, porque la copia de la biblioteca solo se lee si es de la
  // misma cuenta. Y antes de pintar, para que los datos no aparezcan de golpe.
  await restoreQueryCache(queryClient)
  persistQueryCache(queryClient)

  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>
  )
}

void bootstrap(rootElement)
registerServiceWorker()
