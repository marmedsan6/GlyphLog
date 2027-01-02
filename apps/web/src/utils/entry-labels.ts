import type { EntryStatus, EntryType } from '@/types'

export const TYPE_LABELS: Record<EntryType, string> = {
  anime: 'Anime',
  manga: 'Manga',
  game: 'Videojuego',
  series: 'Serie',
  movie: 'Película',
}

export const TYPE_PLURALS: Record<EntryType, string> = {
  anime: 'Anime',
  manga: 'Manga',
  game: 'Juegos',
  series: 'Series',
  movie: 'Películas',
}

export const ENTRY_TYPES: readonly EntryType[] = ['anime', 'manga', 'game', 'series', 'movie']

export const STATUS_LABELS: Record<Exclude<EntryType, 'movie'>, Record<EntryStatus, string>> & {
  movie: Partial<Record<EntryStatus, string>>
} = {
  movie: { plan_to_watch: 'Planeo ver', completed: 'Vista', dropped: 'Abandonada' },
  series: {
    watching: 'Viendo',
    completed: 'Completada',
    on_hold: 'Pausada',
    dropped: 'Abandonada',
    plan_to_watch: 'Planeo ver',
  },
  anime: {
    watching: 'Viendo',
    completed: 'Completado',
    on_hold: 'Pausado',
    dropped: 'Abandonado',
    plan_to_watch: 'Planeo ver',
  },
  manga: {
    watching: 'Leyendo',
    completed: 'Completado',
    on_hold: 'Pausado',
    dropped: 'Abandonado',
    plan_to_watch: 'Planeo leer',
  },
  game: {
    watching: 'Jugando',
    completed: 'Completado',
    on_hold: 'Pausado',
    dropped: 'Abandonado',
    plan_to_watch: 'Planeo jugar',
  },
}

export function getTypeLabel(type: EntryType): string {
  return Object.prototype.hasOwnProperty.call(TYPE_LABELS, type) ? TYPE_LABELS[type] : 'Otro'
}

export function getStatusLabel(type: EntryType, status: EntryStatus): string {
  return STATUS_LABELS[type]?.[status] ?? STATUS_LABELS.anime[status] ?? status
}
