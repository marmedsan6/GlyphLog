import { describe, expect, it } from 'vitest'
import { makeAnime, makeGame, makeManga } from '@/test/fixtures/discover'
import { animeToEntry, gameToEntry, mangaToEntry } from './discover-entry'

describe('discover-entry', () => {
  it('builds a pending anime entry with season, episodes and its AniList id', () => {
    expect(animeToEntry(makeAnime())).toEqual({
      title: 'Lantern Season',
      type: 'anime',
      status: 'plan_to_watch',
      year: 2026,
      cover_image: 'https://img.example/lantern.jpg',
      progress_total: 12,
      season: 'fall',
      external_source: 'anilist',
      external_id: '1001',
    })
  })

  it('builds a pending manga entry with chapters and no season', () => {
    expect(mangaToEntry(makeManga())).toEqual({
      title: 'Paper Crane',
      type: 'manga',
      status: 'plan_to_watch',
      year: 2024,
      cover_image: 'https://img.example/crane.jpg',
      progress_total: 120,
      external_source: 'anilist',
      external_id: '2001',
    })
  })

  it('builds a pending game entry from IGDB without season or total', () => {
    expect(gameToEntry(makeGame())).toEqual({
      title: 'Ember & Iron',
      type: 'game',
      status: 'plan_to_watch',
      year: 2026,
      cover_image: 'https://images.igdb.com/igdb/image/upload/t_cover_big/abc.jpg',
      external_source: 'igdb',
      external_id: '3001',
    })
  })

  it('leaves out a year outside 1950-2100 and a cover longer than 500 characters', () => {
    const entry = animeToEntry(
      makeAnime({ season_year: 1920, cover_url: `https://img.example/${'a'.repeat(600)}` })
    )
    expect(entry).not.toHaveProperty('year')
    expect(entry).not.toHaveProperty('cover_image')
    expect(gameToEntry(makeGame({ year: 2101 }))).not.toHaveProperty('year')
  })

  it('leaves out missing values instead of sending nulls', () => {
    const entry = animeToEntry(
      makeAnime({ season: null, episodes: null, cover_url: null, season_year: null })
    )
    expect(entry).toEqual({
      title: 'Lantern Season',
      type: 'anime',
      status: 'plan_to_watch',
      external_source: 'anilist',
      external_id: '1001',
    })
  })
})
