import { afterEach, describe, expect, it } from 'vitest'
import indexHtml from '../../index.html?raw'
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
