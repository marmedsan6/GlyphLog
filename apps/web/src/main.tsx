import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
// Fuentes self-host (Fontsource) — sin dependencia de CDN. M PLUS 1 se declara en index.css.
import '@fontsource-variable/inter'
import { App } from './App'
import { queryClient } from './lib/query-client'
import { persistQueryCache, restoreQueryCache } from './lib/query-persist'
import { registerServiceWorker } from './lib/service-worker'

const rootElement = document.getElementById('root')

if (!rootElement) {
  throw new Error('[GlyphLog] No se encontró el elemento #root en el DOM. Verifica index.html.')
}

const root = createRoot(rootElement)

// La copia de la biblioteca se lee antes de pintar: si se pinta primero, quien
// abre la app sin cobertura ve el esqueleto de carga y luego los datos aparecen
// de golpe, que es peor que esperar unos milisegundos.
async function start(): Promise<void> {
  await restoreQueryCache(queryClient)
  persistQueryCache(queryClient)
  root.render(
    <StrictMode>
      <App />
    </StrictMode>
  )
}

void start()
registerServiceWorker()
