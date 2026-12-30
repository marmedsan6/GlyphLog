import { describe, expect, it } from 'vitest'
import { attribution, emptyDetails, overview } from '@/test/entry-details'
import type { EntryResponse, ExternalRating } from '@/types'
import {
  formatCountdown,
  formatRating,
  formatVotes,
  getEpisodeCount,
  getEpisodeRanges,
  getLargerTotal,
  getProviderName,
} from './entry-details'

const anime = (overrides: Partial<EntryResponse> = {}) =>
  ({
    type: 'anime',
    progress_unit: 'episodes',
    progress_total: null,
    current_progress: 0,
    ...overrides,
  }) as EntryResponse

const rating = (overrides: Partial<ExternalRating>): ExternalRating => ({
  attribution: attribution('simkl'),
  provider: 'imdb',
  value: 8.9,
  scale: 10,
  votes: null,
  ...overrides,
})

describe('notas externas', () => {
  it('keeps the original scale and names who relays it', () => {
    expect(formatRating(rating({}))).toBe('8,9 / 10')
    expect(getProviderName(rating({}))).toBe('IMDb, vía Simkl')
    expect(getProviderName(rating({ provider: 'simkl' }))).toBe('Simkl')
    const steam = rating({ provider: 'steam', value: 98, scale: 100, votes: 144042 })
    expect(formatRating(steam)).toBe('98 %')
    expect(formatVotes(steam)).toBe('positivas de 144.042 reseñas')
  })
})

describe('rejilla de episodios', () => {
  const episodes = (total: number | null, aired: number | null) =>
    emptyDetails({
      episodes: {
        seasons: [],
        new_season: null,
        attribution: attribution(),
        total,
        aired,
        next_number: null,
        next_airs_at: null,
      },
    })

  it('goes up to the total, or to what has aired or been watched', () => {
    expect(getEpisodeCount(anime({ progress_total: 28 }))).toBe(28)
    expect(getEpisodeCount(anime(), episodes(12, 5))).toBe(12)
    expect(getEpisodeCount(anime(), episodes(null, 1150))).toBe(1150)
    expect(getEpisodeCount(anime({ current_progress: 1200 }), episodes(null, 1150))).toBe(1200)
    expect(getEpisodeCount(anime())).toBe(0)
    expect(getEpisodeCount(anime({ type: 'manga', progress_total: 100 }))).toBe(0)
  })

  it('splits long series in ranges of 100', () => {
    expect(getEpisodeRanges(100)).toEqual([[1, 100]])
    expect(getEpisodeRanges(201)).toEqual([
      [1, 100],
      [101, 200],
      [201, 201],
    ])
  })
})

describe('formatCountdown', () => {
  const now = new Date('2026-12-29T10:00:00Z')
  it.each([
    ['2027-01-01T14:30:00Z', 'dentro de 3 días y 4 horas'],
    ['2026-12-30T10:00:00Z', 'dentro de 1 día'],
    ['2026-12-29T11:05:00Z', 'dentro de 1 hora y 5 min'],
    ['2026-12-29T10:00:30Z', 'dentro de 1 min'],
    ['2026-12-29T10:00:00Z', null],
    ['no es una fecha', null],
  ])('%s → %s', (airsAt, expected) => {
    expect(formatCountdown(new Date(airsAt), now)).toBe(expected)
  })
})

describe('getLargerTotal', () => {
  const details = emptyDetails({ overview: overview({ total: 28 }) })

  it('only offers a total that adds episodes', () => {
    expect(getLargerTotal(anime({ progress_total: 12 }), details)).toBe(28)
    expect(getLargerTotal(anime(), details)).toBe(28)
    expect(getLargerTotal(anime({ progress_total: 28 }), details)).toBeNull()
    expect(getLargerTotal(anime({ progress_total: 40 }), details)).toBeNull()
    expect(getLargerTotal(anime({ current_progress: 30 }), details)).toBeNull()
    expect(getLargerTotal(anime({ type: 'manga', progress_unit: 'volumes' }), details)).toBeNull()
    expect(getLargerTotal(anime())).toBeNull()
  })
})
