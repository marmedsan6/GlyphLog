import type { ForumFilters, ForumSection } from '@/services/forum.service'

export const FORUM_SECTIONS: readonly ForumSection[] = [
  'questions',
  'recommendations',
  'anime_manga',
  'games',
  'series_movies',
  'glyphlog',
]

export const SECTION_NAMES: Record<ForumSection, string> = {
  questions: 'Dudas',
  recommendations: 'Recomendaciones',
  anime_manga: 'Anime y manga',
  games: 'Juegos',
  series_movies: 'Series y películas',
  glyphlog: 'GlyphLog',
}

// Cada sección reutiliza un color que los tres temas ya tienen.
const COLORS: Record<ForumSection, string> = {
  questions: '--warning',
  recommendations: '--chart-movie',
  anime_manga: '--chart-anime',
  games: '--chart-game',
  series_movies: '--chart-series',
  glyphlog: '--muted-foreground',
}

/** Los colores de gráfico solo garantizan 3:1. Mezclados con el del texto llegan a 4,5:1. */
export const sectionInk = (section: ForumSection): string =>
  `color-mix(in oklab, oklch(var(${COLORS[section]})) 75%, oklch(var(--foreground)))`

export const sectionTint = (section: ForumSection): string =>
  `oklch(var(${COLORS[section]}) / 0.13)`

/** Un valor desconocido (un enlace viejo o escrito a mano) cae en «todas». */
export function parseSection(value: string | null): ForumSection | null {
  return FORUM_SECTIONS.find((section) => section === value) ?? null
}

export function parseForumFilters(params: URLSearchParams): ForumFilters {
  const mine = params.get('mine') === 'true'
  return {
    mine,
    section: mine ? null : parseSection(params.get('section')),
    sort: params.get('sort') === 'recent' ? 'recent' : 'popular',
  }
}

export function forumSearch({ section, mine, sort }: ForumFilters): URLSearchParams {
  const params = new URLSearchParams()
  if (mine) params.set('mine', 'true')
  else if (section) params.set('section', section)
  if (sort === 'recent') params.set('sort', sort)
  return params
}
