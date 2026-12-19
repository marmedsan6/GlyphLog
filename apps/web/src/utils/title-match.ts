import type { EntryType, ExternalSource } from '@/types'
import type { DiscoverAnimeItem, DiscoverGameItem, DiscoverMangaItem } from '@/types/discover'
import type { HomeMeResponse } from '@/types/home'

// Espacios en blanco de Unicode (propiedad White_Space), los mismos que usa
// `split_whitespace` en Rust. No vale `\s`: incluye U+FEFF y no incluye U+0085.
const WHITESPACE_RUN =
  /[\t\n\v\f\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]+/g

// NFKC, minúsculas Unicode, cada racha de espacios a uno y sin espacios en los
// extremos. No quita acentos ni signos. Debe dar lo mismo que `normalize_title` en
// apps/api-rust/src/title_match.rs (CA-39 y CA-43 comparten tabla).
export function normalizeTitle(title: string): string {
  // Sin `trim()`: también quita U+FEFF, que para Rust no es espacio.
  const collapsed = title.normalize('NFKC').toLowerCase().replace(WHITESPACE_RUN, ' ')
  return collapsed.replace(/^ | $/g, '')
}

// Lo necesario de un elemento del catálogo para saber si ya está en la biblioteca.
export interface LibraryRef {
  source: ExternalSource
  type: EntryType
  id: number
  titles: (string | null)[]
}

export interface LibraryIndex {
  ids: Record<EntryType, ReadonlySet<string>>
  titles: Record<EntryType, ReadonlySet<string>>
}

function normalizedSet(titles: string[]): ReadonlySet<string> {
  return new Set(titles.map(normalizeTitle).filter(Boolean))
}

export function buildLibraryIndex(me: HomeMeResponse): LibraryIndex {
  const { anilist, igdb } = me.library_external_ids
  return {
    // Cada tipo tiene un solo origen posible (anime y manga en AniList, juegos en
    // IGDB), así que basta con agrupar los ids por tipo.
    ids: {
      anime: new Set(anilist.anime),
      manga: new Set(anilist.manga),
      game: new Set(igdb.game),
    },
    titles: {
      anime: normalizedSet(me.library_titles.anime),
      manga: normalizedSet(me.library_titles.manga),
      game: normalizedSet(me.library_titles.game),
    },
  }
}

// «En tu lista» (D-8): por id externo del mismo tipo o, para las entradas guardadas
// sin id, por título normalizado del mismo tipo.
export function isInLibrary(index: LibraryIndex, ref: LibraryRef): boolean {
  if (index.ids[ref.type].has(String(ref.id))) return true
  const titles = index.titles[ref.type]
  return ref.titles.some((title) => {
    if (!title) return false
    const normalized = normalizeTitle(title)
    return normalized !== '' && titles.has(normalized)
  })
}

export function animeLibraryRef(item: DiscoverAnimeItem): LibraryRef {
  return {
    source: 'anilist',
    type: 'anime',
    id: item.id,
    titles: [item.title_english, item.title_romaji],
  }
}

export function mangaLibraryRef(item: DiscoverMangaItem): LibraryRef {
  return {
    source: 'anilist',
    type: 'manga',
    id: item.id,
    titles: [item.title_english, item.title_romaji],
  }
}

export function gameLibraryRef(item: DiscoverGameItem): LibraryRef {
  return { source: 'igdb', type: 'game', id: item.id, titles: [item.title] }
}
