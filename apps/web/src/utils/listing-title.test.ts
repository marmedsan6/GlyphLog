import { expect, it } from 'vitest'
import type { ListingQuery } from '@/services/ai.service'
import { getListingTitle } from './listing-title'

const base: ListingQuery = {
  source: 'catalog',
  type: 'anime',
  year: 2025,
  season: null,
  month: null,
  genre: null,
}

it.each<[Partial<ListingQuery>, string]>([
  [{}, 'Anime de 2025'],
  [{ season: 'winter' }, 'Anime de invierno de 2025'],
  [{ type: 'series', month: 9 }, 'Series de septiembre de 2025'],
  [{ type: 'game', genre: 'horror' }, 'Juegos de terror de 2025'],
  [{ type: 'movie', genre: 'comedy', month: 1 }, 'Películas de comedia de enero de 2025'],
  [
    { source: 'collection', season: 'winter', status: 'completed' },
    'Tu colección: anime de invierno de 2025 · Completado',
  ],
  [{ source: 'collection', type: 'game', year: null }, 'Tu colección: juegos'],
])('titula %o', (query, title) => {
  expect(getListingTitle({ ...base, ...query })).toBe(title)
})
