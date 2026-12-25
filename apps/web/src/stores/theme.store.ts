import { create } from 'zustand'

type Theme = 'light' | 'dark'

/**
 * Temas de color. Cada uno tiene versión clara y oscura en index.css, así que el tema
 * de color y el modo (`theme`) son independientes. El primero es el de por defecto.
 *
 * El script inline de index.html repite estos valores porque se ejecuta antes que
 * cualquier módulo; theme-boot-script.test.ts comprueba que coinciden.
 */
export const COLOR_THEMES = ['mando', 'metro', 'sala-de-cine'] as const
export type ColorTheme = (typeof COLOR_THEMES)[number]

const DEFAULT_COLOR_THEME: ColorTheme = 'mando'
const THEME_KEY = 'glyphlog-theme'
const COLOR_THEME_KEY = 'glyphlog-color-theme'

interface ThemeState {
  theme: Theme
  colorTheme: ColorTheme
  setTheme: (theme: Theme) => void
  toggleTheme: () => void
  setColorTheme: (colorTheme: ColorTheme) => void
}

/**
 * Store global del tema (modo claro/oscuro y tema de color) con Zustand.
 *
 * ¿Por qué Zustand en lugar de Context?
 * - No requiere envolver la app en un Provider para acceder al estado en cualquier lado.
 * - La persistencia en localStorage se maneja manualmente para tener control sobre
 *   las claves usadas y poder leerlas desde el script inline de FOUC.
 * - El script inline en index.html lee localStorage ANTES de que React cargue,
 *   eliminando el flash de contenido no estilizado.
 */
function readStored(key: string): string | null {
  if (typeof window === 'undefined' || typeof localStorage === 'undefined') return null
  try {
    return localStorage.getItem(key)
  } catch {
    // localStorage puede no estar disponible en entornos de test o SSR
    return null
  }
}

function getInitialTheme(): Theme {
  return readStored(THEME_KEY) === 'dark' ? 'dark' : 'light'
}

function getInitialColorTheme(): ColorTheme {
  const stored = readStored(COLOR_THEME_KEY)
  return COLOR_THEMES.find((id) => id === stored) ?? DEFAULT_COLOR_THEME
}

export const useThemeStore = create<ThemeState>((set) => ({
  theme: getInitialTheme(),
  colorTheme: getInitialColorTheme(),

  setTheme: (theme: Theme) => {
    localStorage.setItem(THEME_KEY, theme)
    set({ theme })
  },

  toggleTheme: () =>
    set((state) => {
      const next = state.theme === 'light' ? 'dark' : 'light'
      localStorage.setItem(THEME_KEY, next)
      return { theme: next }
    }),

  setColorTheme: (colorTheme: ColorTheme) => {
    localStorage.setItem(COLOR_THEME_KEY, colorTheme)
    set({ colorTheme })
  },
}))
