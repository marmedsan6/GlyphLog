import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
// Fuentes self-host (Fontsource) — sin dependencia de CDN. M PLUS 1 se declara en index.css.
import '@fontsource-variable/inter'
import { App } from './App'
import { ThemeProvider } from './components/shared/theme-provider'
import { queryClient } from './lib/query-client'
import {
  clearOfflineLibrary,
  keepOfflineLibrary,
  readOfflineLibrary,
  type OfflineLibrary,
} from './lib/offline-library'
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
// sigue valiendo, se entra sin pasar por la pantalla de acceso. Si no, la app
// arranca como invitada; y si el servidor no contesta y hay una copia de la
// biblioteca en el dispositivo, se enseña esa copia (ADR-035).
//
// El contenedor llega ya comprobado: el estrechamiento de `rootElement` no
// viaja al cuerpo de una función.
async function bootstrap(root: HTMLElement): Promise<void> {
  const session = await restoreSession()
  if (session.state === 'unreachable') {
    const library = await readOfflineLibrary()
    if (library) {
      await renderOffline(root, library)
      return
    }
  }
  if (session.state === 'closed') await clearOfflineLibrary()

  // También al entrar más tarde desde la pantalla de acceso.
  const offlineLibrary = keepOfflineLibrary(queryClient)
  useAuthStore.subscribe((auth) => {
    if (auth.isAuthenticated) offlineLibrary.refresh()
  })
  if (session.state === 'open') {
    useAuthStore.getState().login(session.token)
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

async function renderOffline(root: HTMLElement, library: OfflineLibrary): Promise<void> {
  const { OfflineLibraryPage } = await import('./pages/offline/offline-library.page')
  createRoot(root).render(
    <StrictMode>
      <ThemeProvider>
        <OfflineLibraryPage library={library} onRetry={reload} />
      </ThemeProvider>
    </StrictMode>
  )
}

function reload(): void {
  window.location.reload()
}

void bootstrap(rootElement)
registerServiceWorker()
