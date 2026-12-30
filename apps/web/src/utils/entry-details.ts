import type {
  Attribution,
  DetailSource,
  EntryDetails,
  EntryResponse,
  EntryType,
  ExternalRating,
  RelatedItem,
} from '@/types'
import { formatAmount, getProgressUnit } from './tracking'

// Textos y reglas de lo que enseña la ficha con los datos de los catálogos.

export const SOURCE_NAMES: Record<DetailSource, string> = {
  trakt: 'Trakt',
  anilist: 'AniList',
  igdb: 'IGDB',
  simkl: 'Simkl',
  steam: 'Steam',
}

export const CATALOG_NAMES: Record<EntryType, string> = {
  anime: 'AniList',
  manga: 'AniList',
  game: 'IGDB',
  series: 'Trakt',
  movie: 'Trakt',
}

const PROVIDER_NAMES: Record<ExternalRating['provider'], string> = {
  trakt: 'Trakt',
  anilist: 'AniList',
  simkl: 'Simkl',
  imdb: 'IMDb',
  my_anime_list: 'MyAnimeList',
  igdb_critics: 'Crítica',
  igdb_users: 'Jugadores',
  steam: 'Steam',
}

export function getProviderName(rating: ExternalRating): string {
  const name = PROVIDER_NAMES[rating.provider]
  const source = SOURCE_NAMES[rating.attribution.source]
  return name === source ? name : `${name}, vía ${source}`
}

// Steam no da una nota, sino cuántas reseñas son positivas.
export function formatRating({ provider, value, scale }: ExternalRating): string {
  return provider === 'steam' ? `${formatAmount(value)} %` : `${formatAmount(value)} / ${scale}`
}

export function formatVotes({ provider, votes }: ExternalRating): string | null {
  if (votes == null) return provider === 'steam' ? 'reseñas positivas' : null
  const count = new Intl.NumberFormat('es-ES').format(votes)
  return provider === 'steam' ? `positivas de ${count} reseñas` : `${count} votos`
}

export const RELATION_LABELS: Record<RelatedItem['relation'], string> = {
  source: 'Obra original',
  prequel: 'Precuela',
  sequel: 'Secuela',
  parent: 'Obra principal',
  side_story: 'Historia paralela',
  spin_off: 'Spin-off',
  adaptation: 'Adaptación',
  alternative: 'Versión alternativa',
  summary: 'Resumen',
  compilation: 'Recopilación',
  expansion: 'Expansión',
  dlc: 'Contenido descargable',
  remake: 'Remake',
  remaster: 'Remasterización',
  similar: 'Similares',
  series: 'De la misma saga',
  other: 'Otra relación',
}

type Airing = NonNullable<NonNullable<EntryDetails['overview']>['airing']>

export function getAiringLabel(airing: Airing, type: EntryType): string {
  const labels: Record<Airing, string> = {
    finished: 'Terminada',
    releasing: type === 'manga' ? 'En publicación' : 'En emisión',
    upcoming: 'Sin estrenar',
    cancelled: 'Cancelada',
    hiatus: 'En pausa',
  }
  return labels[airing]
}

// Valores de AniList. Uno desconocido se enseña sin guiones bajos.
const CATALOG_TERMS: Record<string, string> = {
  series: 'Serie',
  tv: 'Serie de TV',
  tv_short: 'Serie corta',
  movie: 'Película',
  special: 'Especial',
  ova: 'OVA',
  ona: 'ONA',
  music: 'Vídeo musical',
  manga: 'Manga',
  novel: 'Novela',
  one_shot: 'One-shot',
  original: 'Original',
  light_novel: 'Novela ligera',
  web_novel: 'Novela web',
  visual_novel: 'Novela visual',
  video_game: 'Videojuego',
  game: 'Juego',
  comic: 'Cómic',
  anime: 'Anime',
  live_action: 'Imagen real',
  other: 'Otro',
}

export function getCatalogTerm(value: string): string {
  return CATALOG_TERMS[value] ?? value.replace(/_/g, ' ')
}

const ROLE_LABELS: Record<string, string> = {
  'Story & Art': 'Historia y dibujo',
  Story: 'Historia',
  Art: 'Dibujo',
  'Original Creator': 'Creación original',
  'Original Story': 'Historia original',
  'Character Design': 'Diseño de personajes',
  Illustration: 'Ilustración',
}

export function getRoleLabel(role: string): string {
  return ROLE_LABELS[role] ?? role
}

const dateFormat = new Intl.DateTimeFormat('es-ES', { dateStyle: 'medium' })
const airingFormat = new Intl.DateTimeFormat('es-ES', {
  weekday: 'long',
  day: 'numeric',
  month: 'long',
  hour: '2-digit',
  minute: '2-digit',
})

export function formatFetchedAt({ fetched_at }: Attribution): string {
  return dateFormat.format(new Date(fetched_at))
}

function plural(value: number, singular: string, many: string): string {
  return `${value} ${value === 1 ? singular : many}`
}

// «dentro de 3 días y 4 horas». `null` si ya ha pasado.
export function formatCountdown(airsAt: Date, now: Date): string | null {
  const minutes = Math.ceil((airsAt.getTime() - now.getTime()) / 60_000)
  if (!(minutes > 0)) return null
  const days = Math.floor(minutes / 1440)
  const hours = Math.floor((minutes % 1440) / 60)
  const rest = minutes % 60
  const parts =
    days > 0
      ? [plural(days, 'día', 'días'), hours > 0 && plural(hours, 'hora', 'horas')]
      : [hours > 0 && plural(hours, 'hora', 'horas'), rest > 0 && `${rest} min`]
  return `dentro de ${parts.filter(Boolean).join(' y ')}`
}

export function formatAiringDate(airsAt: Date): string {
  return airingFormat.format(airsAt)
}

// Cuántos botones lleva la rejilla. Sin total se llega hasta lo emitido o lo ya visto.
export function getEpisodeCount(entry: EntryResponse, details?: EntryDetails): number {
  if (entry.type === 'series' && entry.seasons?.length)
    return entry.seasons.reduce((sum, s) => sum + s.episodes, 0)
  if ((entry.type !== 'anime' && entry.type !== 'series') || getProgressUnit(entry) !== 'episodes')
    return 0
  const known = entry.progress_total ?? details?.episodes?.total ?? details?.episodes?.aired ?? 0
  return Math.floor(Math.max(known, entry.current_progress ?? 0))
}

const CHUNK = 100

// Tramos de 100: `[1, 100], [101, 200]…`
export function getEpisodeRanges(count: number): [number, number][] {
  return Array.from({ length: Math.ceil(count / CHUNK) }, (_, index) => [
    index * CHUNK + 1,
    Math.min(count, (index + 1) * CHUNK),
  ])
}

// Total del catálogo que la ficha puede proponer: solo si la obra es más larga de lo apuntado.
export function getLargerTotal(entry: EntryResponse, details?: EntryDetails): number | null {
  if (entry.type === 'series' && entry.external_source === 'trakt') return null
  const total = details?.overview?.total
  const unit = getProgressUnit(entry)
  if (total == null || (unit !== 'episodes' && unit !== 'chapters')) return null
  if (total < (entry.current_progress ?? 0)) return null
  return entry.progress_total == null || total > entry.progress_total ? total : null
}

export function getJustWatchUrl(title: string): string {
  return `https://www.justwatch.com/es/buscar?q=${encodeURIComponent(title)}`
}
