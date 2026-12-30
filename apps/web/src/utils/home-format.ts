import { getTypeLabel } from './entry-labels'
import { getProgressUnit } from './tracking'
import { formatSeriesProgress, episodeLabel } from './series-progress'
import type { ContinuingItem, WeekPace } from '@/types/home'
import { getSeasonLabel } from './season-labels'

// Formatos de la capa personal de la portada («Sigues viendo» y «Tu ritmo»).

const decimalFormat = new Intl.NumberFormat('es-ES', { maximumFractionDigits: 1 })
const weekdayFormat = new Intl.DateTimeFormat('es-ES', { weekday: 'long' })

const SHORT_MONTHS = [
  'ene',
  'feb',
  'mar',
  'abr',
  'may',
  'jun',
  'jul',
  'ago',
  'sept',
  'oct',
  'nov',
  'dic',
]

const UPCOMING_WINDOW_MS = 7 * 24 * 60 * 60 * 1000

// Notas y cantidades que llegan como float: 9 → «9», 8.5 → «8,5».
export function formatDecimal(value: number): string {
  return decimalFormat.format(value)
}

// «2026-12-07» → «7 dic». Se lee por partes para que la zona del navegador no mueva
// el día (el servidor ya calcula las semanas en hora de Madrid).
export function formatWeekStart(isoDate: string): string {
  const [, month, day] = isoDate.split('-').map(Number)
  return `${day} ${SHORT_MONTHS[month - 1]}`
}

function countLabel(value: number, singular: string, plural: string): string {
  return `${formatDecimal(value)} ${value === 1 ? singular : plural}`
}

// «Semana del 7 dic: 10 episodios, 3 capítulos, 2 h» (capítulos y horas solo si no
// son cero).
export function getPaceLabel(week: WeekPace): string {
  const parts = [countLabel(week.episodes, 'episodio', 'episodios')]
  if (week.chapters !== 0) parts.push(countLabel(week.chapters, 'capítulo', 'capítulos'))
  if (week.movies) parts.push(countLabel(week.movies, 'película', 'películas'))
  if (week.hours !== 0) parts.push(`${formatDecimal(week.hours)} h`)
  return `Semana del ${formatWeekStart(week.week_start)}: ${parts.join(', ')}`
}

// Bajo el título: la temporada para un anime que la tiene; si no, el tipo.
export function getContinuingSubtitle(item: ContinuingItem): string {
  if (item.type === 'anime' && item.season) return getSeasonLabel(item.season, item.year)
  return getTypeLabel(item.type)
}

// «Episodio 10 de 12», «Capítulo 241», «12 h de 40 h»…
export function getContinuingProgress(item: ContinuingItem): string {
  if (item.type === 'series') return formatSeriesProgress(item.current_progress ?? 0, item.seasons)
  const unit = getProgressUnit(item)
  const current = formatDecimal(item.current_progress ?? 0)
  const total = item.progress_total != null ? formatDecimal(item.progress_total) : null

  switch (unit) {
    case 'views':
      return item.current_progress ? 'Vista' : 'Planeo ver'
    case 'hours':
      return total ? `${current} h de ${total} h` : `${current} h`
    case 'minutes':
      return total ? `${current} min de ${total} min` : `${current} min`
    case 'percentage':
      return `${current} %`
    case 'volumes':
      return total ? `Volumen ${current} de ${total}` : `Volumen ${current}`
    case 'chapters':
      return total ? `Capítulo ${current} de ${total}` : `Capítulo ${current}`
    case 'episodes':
      return total ? `Episodio ${current} de ${total}` : `Episodio ${current}`
  }
}

// «El 12 sale el viernes» si el próximo episodio sale en los próximos 7 días, con el
// día de la semana en la zona del navegador.
export function getNextEpisodeNotice(item: ContinuingItem, now: Date): string | null {
  if (!item.next_episode) return null
  const airingAt = new Date(item.next_episode.airing_at)
  const wait = airingAt.getTime() - now.getTime()
  if (Number.isNaN(wait) || wait <= 0 || wait > UPCOMING_WINDOW_MS) return null
  if (item.type === 'series')
    return `${episodeLabel(item.next_episode.number, item.seasons)} sale el ${weekdayFormat.format(airingAt)}`
  return `El ${item.next_episode.number} sale el ${weekdayFormat.format(airingAt)}`
}
