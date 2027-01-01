import type { ListingQuery } from '@/services/ai.service'
import type { AnimeSeason, EntryType } from '@/types'
import { MONTHS } from './discover-format'
import { getStatusLabel } from './entry-labels'

const TYPES: Record<EntryType, string> = {
  anime: 'Anime',
  manga: 'Manga',
  game: 'Juegos',
  series: 'Series',
  movie: 'Películas',
}

const SEASONS: Record<AnimeSeason, string> = {
  winter: 'invierno',
  spring: 'primavera',
  summer: 'verano',
  fall: 'otoño',
}

/** Cómo se dice cada género detrás del tipo: «Juegos de terror». */
const GENRES: Record<NonNullable<ListingQuery['genre']>, string> = {
  action: 'de acción',
  adventure: 'de aventuras',
  animation: 'de animación',
  comedy: 'de comedia',
  crime: 'de crimen',
  documentary: 'documentales',
  drama: 'de drama',
  ecchi: 'ecchi',
  family: 'para toda la familia',
  fantasy: 'de fantasía',
  fighting: 'de lucha',
  history: 'de historia',
  horror: 'de terror',
  indie: 'indie',
  'mahou-shoujo': 'de mahō shōjo',
  mecha: 'de mechas',
  music: 'de música',
  mystery: 'de misterio',
  platform: 'de plataformas',
  psychological: 'de género psicológico',
  puzzle: 'de puzles',
  racing: 'de carreras',
  reality: 'de telerrealidad',
  romance: 'de romance',
  rpg: 'de rol',
  'sci-fi': 'de ciencia ficción',
  shooter: 'de disparos',
  simulator: 'de simulación',
  'slice-of-life': 'de recuentos de la vida',
  sports: 'de deportes',
  strategy: 'de estrategia',
  superhero: 'de superhéroes',
  supernatural: 'de género sobrenatural',
  thriller: 'de suspense',
  war: 'de guerra',
  western: 'del Oeste',
}

/**
 * «Anime de invierno de 2025», «Juegos de terror de 2025»; de lo tuyo, «Tu colección: anime de
 * invierno de 2025 · Completado».
 */
export function getListingTitle(query: ListingQuery): string {
  const { source, type, year, season, month, genre, status } = query
  const title = [
    TYPES[type],
    genre && (GENRES[genre] ?? genre),
    season ? `de ${SEASONS[season]}` : month && `de ${MONTHS[month - 1]}`,
    year && `de ${year}`,
  ]
    .filter(Boolean)
    .join(' ')
  if (source === 'catalog') return title
  return `Tu colección: ${title.toLowerCase()}${status ? ` · ${getStatusLabel(type, status)}` : ''}`
}
