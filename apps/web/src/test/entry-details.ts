import type { Attribution, EntryDetails, RelatedItem } from '@/types'

export function attribution(source: Attribution['source'] = 'anilist'): Attribution {
  return {
    source,
    source_url: `https://example.invalid/${source}`,
    fetched_at: '2026-12-29T10:00:00Z',
  }
}

export function emptyDetails(overrides: Partial<EntryDetails> = {}): EntryDetails {
  return {
    overview: null,
    ratings: [],
    episodes: null,
    playtime: null,
    people: null,
    watch: null,
    related: null,
    pages: [],
    unavailable: [],
    ...overrides,
  }
}

export function overview(
  overrides: Partial<NonNullable<EntryDetails['overview']>> = {}
): NonNullable<EntryDetails['overview']> {
  return {
    attribution: attribution(),
    synopsis_language: 'en',
    synopsis: 'An elf mage.\n\nShe travels north.',
    banner_image: null,
    genres: ['Adventure'],
    airing: 'releasing',
    origin: 'manga',
    format: 'tv',
    total: 28,
    volumes: null,
    minutes: 24,
    studios: ['MADHOUSE'],
    directors: [],
    publishers: [],
    platforms: [],
    game_modes: [],
    ...overrides,
  }
}

export function relatedItem(overrides: Partial<RelatedItem> = {}): RelatedItem {
  return {
    relation: 'sequel',
    type: 'anime',
    title: 'Frieren 2',
    year: 2026,
    season: 'winter',
    cover_image: null,
    progress_total: 10,
    external_source: 'anilist',
    external_id: '182255',
    entry_id: null,
    entry_status: null,
    ...overrides,
  }
}
