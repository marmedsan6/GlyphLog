import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
// Fuentes self-host (Fontsource) — sin dependencia de CDN. M PLUS 1 se declara en index.css.
import '@fontsource-variable/inter'
import { App } from './App'

const rootElement = document.getElementById('root')

if (!rootElement) {
  throw new Error('[GlyphLog] No se encontró el elemento #root en el DOM. Verifica index.html.')
}

createRoot(rootElement).render(
  <StrictMode>
    <App />
  </StrictMode>
)
