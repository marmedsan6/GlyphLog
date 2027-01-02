import type { ListingItem } from '@/services/ai.service'
import type { ForumWork } from '@/services/forum.service'
import type { EntryCreate, RelatedItem } from '@/types'
import type { DiscoverAnimeItem, DiscoverGameItem, DiscoverMangaItem } from '@/types/discover'

// La API rechaza con 422 un año fuera de 1950–2100 o una URL de portada de más de
// 500 caracteres; en esos casos se omiten para que el alta no falle (EC-17).
const MIN_YEAR = 1950
const MAX_YEAR = 2100
const MAX_COVER_URL_LENGTH = 500

function optionalYear(year: number | null): Pick<EntryCreate, 'year'> {
  return year != null && year >= MIN_YEAR && year <= MAX_YEAR ? { year } : {}
}

function optionalCover(url: string | null): Pick<EntryCreate, 'cover_image'> {
  return url && url.length <= MAX_COVER_URL_LENGTH ? { cover_image: url } : {}
}

function optionalTotal(total: number | null): Pick<EntryCreate, 'progress_total'> {
  return total != null ? { progress_total: total } : {}
}

export function animeToEntry(item: DiscoverAnimeItem): EntryCreate {
  return {
    title: item.title,
    type: 'anime',
    status: 'plan_to_watch',
    ...optionalYear(item.season_year),
    ...optionalCover(item.cover_url),
    ...optionalTotal(item.episodes),
    ...(item.season ? { season: item.season } : {}),
    external_source: 'anilist',
    external_id: String(item.id),
  }
}

export function mangaToEntry(item: DiscoverMangaItem): EntryCreate {
  return {
    title: item.title,
    type: 'manga',
    status: 'plan_to_watch',
    ...optionalYear(item.year),
    ...optionalCover(item.cover_url),
    ...optionalTotal(item.chapters),
    external_source: 'anilist',
    external_id: String(item.id),
  }
}

export function gameToEntry(item: DiscoverGameItem): EntryCreate {
  return {
    title: item.title,
    type: 'game',
    status: 'plan_to_watch',
    ...optionalYear(item.year),
    ...optionalCover(item.cover_url),
    external_source: 'igdb',
    external_id: String(item.id),
  }
}

export function relatedToEntry(item: RelatedItem): EntryCreate {
  return {
    title: item.title,
    type: item.type,
    status: 'plan_to_watch',
    ...optionalYear(item.year),
    ...optionalCover(item.cover_image),
    ...(item.external_source === 'trakt' ? {} : optionalTotal(item.progress_total)),
    ...(item.season ? { season: item.season } : {}),
    external_source: item.external_source,
    external_id: item.external_id,
  }
}

export function listingToEntry(item: ListingItem): EntryCreate {
  return {
    title: item.title,
    type: item.type,
    status: 'plan_to_watch',
    ...optionalYear(item.year),
    ...optionalCover(item.cover_url),
    ...(item.external_source === 'trakt' ? {} : optionalTotal(item.progress_total)),
    ...(item.season ? { season: item.season } : {}),
    external_source: item.external_source,
    external_id: item.external_id,
  }
}

export function forumWorkToEntry(work: ForumWork): EntryCreate {
  return {
    title: work.title,
    type: work.type,
    status: 'plan_to_watch',
    ...optionalCover(work.cover_image),
    external_source: work.external_source,
    external_id: work.external_id,
  }
}
