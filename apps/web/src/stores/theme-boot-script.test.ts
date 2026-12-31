import { afterEach, describe, expect, it } from 'vitest'
import indexHtml from '../../index.html?raw'
import nginxConf from '../../nginx.minipc.conf?raw'
import { COLOR_THEMES } from './theme.store'

// Ejecuta el script inline de index.html, el que evita el parpadeo antes de que cargue React.
function runBootScript(stored: Record<string, string>): void {
  const script = /<script>([\s\S]*?)<\/script>/.exec(indexHtml)?.[1]
  if (!script) throw new Error('index.html no tiene script inline')
  const localStorage = { getItem: (key: string) => stored[key] ?? null }
  new Function('localStorage', script)(localStorage)
}

describe('index.html boot script', () => {
  const root = document.documentElement

  afterEach(() => {
    root.classList.remove('dark')
    delete root.dataset.theme
  })

  // La CSP de producción no admite scripts en línea salvo este, por su huella.
  it('is the inline script the production CSP allows', async () => {
    const script = /<script>([\s\S]*?)<\/script>/.exec(indexHtml)?.[1]
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(script))
    const hash = btoa(String.fromCharCode(...new Uint8Array(digest)))
    expect(nginxConf).toContain(`'sha256-${hash}'`)
  })

  it.each(COLOR_THEMES)('applies the stored color theme %s', (colorTheme) => {
    runBootScript({ 'glyphlog-color-theme': colorTheme })
    expect(root.dataset.theme).toBe(colorTheme)
    expect(root).not.toHaveClass('dark')
  })

  it('applies dark mode together with the color theme', () => {
    runBootScript({ 'glyphlog-theme': 'dark', 'glyphlog-color-theme': 'metro' })
    expect(root.dataset.theme).toBe('metro')
    expect(root).toHaveClass('dark')
  })

  it.each<Record<string, string>>([{}, { 'glyphlog-color-theme': 'biblioteca' }])(
    'uses Mando with %j',
    (stored) => {
      runBootScript(stored)
      expect(root.dataset.theme).toBe('mando')
    }
  )
})
