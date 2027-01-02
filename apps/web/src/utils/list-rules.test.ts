import { describe, expect, it } from 'vitest'
import { describeFilters, describeList } from './list-rules'

describe('descripción de una lista', () => {
  it('dice los filtros en el orden de la pantalla y en español', () => {
    expect(
      describeFilters({ type: 'series', status: 'watching', genre: 'Sci-Fi', min_rating: 9 })
    ).toBe('serie, en curso, ciencia ficción, nota de 9 o más')
    expect(describeFilters({ type: 'movie', status: 'completed' })).toBe('película, vista')
    expect(describeFilters({ type: 'game', status: null })).toBe('juego')
    expect(describeFilters({})).toBe('toda tu colección')
  })

  it('solo cuenta los filtros de las que se llenan solas', () => {
    expect(describeList({ total: 1, filters: null })).toBe('1 obra')
    expect(describeList({ total: 3, filters: { min_rating: 9 } })).toBe(
      '3 obras. Se rellena sola: nota de 9 o más'
    )
  })
})
