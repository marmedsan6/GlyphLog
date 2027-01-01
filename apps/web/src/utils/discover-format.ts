import type { AnimeSeason } from '@/types'

const scoreFormat = new Intl.NumberFormat('es-ES', {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
})

export const MONTHS = [
  'enero',
  'febrero',
  'marzo',
  'abril',
  'mayo',
  'junio',
  'julio',
  'agosto',
  'septiembre',
  'octubre',
  'noviembre',
  'diciembre',
]

const SEASON_ORDER: AnimeSeason[] = ['winter', 'spring', 'summer', 'fall']

export interface SeasonAndYear {
  season: AnimeSeason
  year: number
}

// Nota de AniList sobre 10 con un decimal: 8.2 → «8,2».
export function formatScore(score: number): string {
  return scoreFormat.format(score)
}

// Recuentos enteros con punto de miles: 18400 → «18.400». Se agrupa a mano porque
// Intl con es-ES deja sin agrupar las cuatro cifras («9800») y `useGrouping: 'always'`
// no está en los tipos ES2020 del proyecto; así «9.800» y «18.400» se leen igual.
export function formatCount(value: number): string {
  return Math.round(value)
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, '.')
}

// «PS5 y PC», «PC, PS5 y Xbox». Se une a mano para que siempre sea «y».
export function formatList(items: string[]): string {
  if (items.length <= 1) return items.join('')
  return `${items.slice(0, -1).join(', ')} y ${items[items.length - 1]}`
}

// «2026-12-04» → «4 de diciembre». La fecha ya viene en hora de Madrid, así que se
// lee por partes para que la zona del navegador no la mueva de día.
export function formatReleaseDate(isoDate: string): string {
  const [, month, day] = isoDate.split('-').map(Number)
  return `${day} de ${MONTHS[month - 1]}`
}

export function getNextSeason(season: AnimeSeason, year: number): SeasonAndYear {
  const index = SEASON_ORDER.indexOf(season)
  if (index === SEASON_ORDER.length - 1) return { season: 'winter', year: year + 1 }
  return { season: SEASON_ORDER[index + 1], year }
}

export function getSeasonStartMonth(season: AnimeSeason): string {
  return MONTHS[SEASON_ORDER.indexOf(season) * 3]
}

// Temporada en curso con las fronteras de Madrid, como el servidor. Solo se usa para
// rotular el selector mientras llega (o si falla) la respuesta de la temporada.
export function getSeasonForDate(date: Date): SeasonAndYear {
  const parts = new Intl.DateTimeFormat('en-US', {
    timeZone: 'Europe/Madrid',
    year: 'numeric',
    month: 'numeric',
  }).formatToParts(date)
  const year = Number(parts.find((part) => part.type === 'year')?.value)
  const month = Number(parts.find((part) => part.type === 'month')?.value)
  return { season: SEASON_ORDER[Math.floor((month - 1) / 3)], year }
}
