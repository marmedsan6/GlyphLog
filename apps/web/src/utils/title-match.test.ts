import { describe, expect, it } from 'vitest'
import type { HomeMeResponse } from '@/types/home'
import { makeAnime, makeGame, makeManga, makeReleases } from '@/test/fixtures/discover'
import { makeHomeMe } from '@/test/fixtures/home'
import {
  animeLibraryRef,
  buildLibraryIndex,
  gameLibraryRef,
  isInLibrary,
  mangaLibraryRef,
  normalizeTitle,
  releaseLibraryRef,
} from './title-match'

function library(overrides: Partial<HomeMeResponse> = {}) {
  return buildLibraryIndex(makeHomeMe(overrides))
}

describe('normalizeTitle', () => {
  // Misma tabla que el test de Rust (title_match.rs, CA-39).
  it.each([
    ["  Frieren:  Beyond Journey's End ", "frieren: beyond journey's end"],
    ['ＳＰＹ×ＦＡＭＩＬＹ', 'spy×family'],
    ['KUSURIYA NO\tHITORIGOTO', 'kusuriya no hitorigoto'],
    ['Pokémon', 'pokémon'],
    ['', ''],
  ])('CA-43: %j → %j', (input, expected) => {
    expect(normalizeTitle(input)).toBe(expected)
  })

  it('collapses the same whitespace as Rust (NEL yes, BOM no)', () => {
    expect(normalizeTitle('a\u0085\u3000 b')).toBe('a b')
    expect(normalizeTitle('\uFEFFa\uFEFFb\uFEFF')).toBe('\uFEFFa\uFEFFb\uFEFF')
  })
})

describe('isInLibrary', () => {
  it('CA-43: matches an anime by its romaji title against anime titles only', () => {
    const index = library({
      library_titles: { anime: ['  CHOUCHIN NO  kisetsu'], manga: [], game: [], series: [], movie: [] },
    })

    expect(isInLibrary(index, animeLibraryRef(makeAnime()))).toBe(true)
    expect(
      isInLibrary(index, mangaLibraryRef(makeManga({ title_romaji: 'Chouchin no Kisetsu' })))
    ).toBe(false)
  })

  it('CA-43 (EC-16): a manga title does not mark an anime with the same title', () => {
    const index = library({ library_titles: { anime: [], manga: ['Monster'], game: [], series: [], movie: [] } })

    expect(
      isInLibrary(
        index,
        animeLibraryRef(makeAnime({ title_english: 'Monster', title_romaji: null }))
      )
    ).toBe(false)
    expect(
      isInLibrary(
        index,
        mangaLibraryRef(makeManga({ title_english: null, title_romaji: 'MONSTER' }))
      )
    ).toBe(true)
  })

  it('CA-43: games match by their title', () => {
    const index = library({ library_titles: { anime: [], manga: [], game: ['ember & iron'], series: [], movie: [] } })

    expect(isInLibrary(index, gameLibraryRef(makeGame()))).toBe(true)
  })

  it('an item without titles never matches an empty stored title', () => {
    const index = library({ library_titles: { anime: [''], manga: [], game: [], series: [], movie: [] } })

    expect(
      isInLibrary(index, animeLibraryRef(makeAnime({ title_english: null, title_romaji: null })))
    ).toBe(false)
  })

  it('CA-56: an anime whose AniList id is in the library matches even with another title', () => {
    const index = library({
      library_external_ids: { anilist: { anime: ['1001'], manga: [] }, igdb: { game: [] }, trakt: { series: [], movie: [] } },
    })

    expect(
      isInLibrary(index, animeLibraryRef(makeAnime({ id: 1001, title_english: 'Otro título' })))
    ).toBe(true)
  })

  it('CA-56: the same id saved as a manga does not mark an anime', () => {
    const index = library({
      library_external_ids: { anilist: { anime: [], manga: ['1001'] }, igdb: { game: [] }, trakt: { series: [], movie: [] } },
    })

    expect(isInLibrary(index, animeLibraryRef(makeAnime({ id: 1001 })))).toBe(false)
    expect(isInLibrary(index, mangaLibraryRef(makeManga({ id: 1001 })))).toBe(true)
  })

  it('CA-56: games match by their IGDB id', () => {
    const index = library({
      library_external_ids: { anilist: { anime: ['3001'], manga: [] }, igdb: { game: ['3001'] }, trakt: { series: [], movie: [] } },
    })

    expect(isInLibrary(index, gameLibraryRef(makeGame({ id: 3001, title: 'Otro' })))).toBe(true)
    expect(isInLibrary(index, gameLibraryRef(makeGame({ id: 3002, title: 'Otro' })))).toBe(false)
  })

  it('series and movies match by their Trakt id without mixing both numberings', () => {
    const index = library({
      library_external_ids: {
        anilist: { anime: [], manga: [] },
        igdb: { game: [] },
        trakt: { series: ['5001'], movie: [] },
      },
    })
    const [item] = makeReleases('series', ['Salt Lighthouse']).items

    expect(isInLibrary(index, releaseLibraryRef(item, 'series'))).toBe(true)
    expect(isInLibrary(index, releaseLibraryRef(item, 'movie'))).toBe(false)
  })

  it('a copy saved on the device before series existed in the homepage still works', () => {
    const old = {
      ...makeHomeMe(),
      library_titles: { anime: ['Monster'], manga: [], game: [] },
      library_external_ids: { anilist: { anime: [], manga: [] }, igdb: { game: [] } },
    } as unknown as HomeMeResponse
    const index = buildLibraryIndex(old)

    expect(index.ids.series.size + index.titles.movie.size).toBe(0)
    expect(index.titles.anime.has('monster')).toBe(true)
  })
})
