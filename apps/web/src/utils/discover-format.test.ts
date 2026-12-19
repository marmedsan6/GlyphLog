import { describe, expect, it } from 'vitest'
import {
  formatCount,
  formatList,
  formatReleaseDate,
  formatScore,
  getNextSeason,
  getSeasonForDate,
  getSeasonStartMonth,
} from './discover-format'
import { getSeasonLabel } from './season-labels'

describe('discover-format', () => {
  it('formats scores with one decimal and a comma', () => {
    expect(formatScore(8.2)).toBe('8,2')
    expect(formatScore(8)).toBe('8,0')
    expect(formatScore(7.55)).toBe('7,6')
  })

  it('formats large numbers with the es-ES thousands separator', () => {
    expect(formatCount(18400)).toBe('18.400')
    expect(formatCount(1250000)).toBe('1.250.000')
    // También con cuatro cifras, para que la lista de juegos sea homogénea.
    expect(formatCount(9800)).toBe('9.800')
    expect(formatCount(980)).toBe('980')
  })

  it('joins lists with «y»', () => {
    expect(formatList(['PS5', 'PC'])).toBe('PS5 y PC')
    expect(formatList(['PC', 'PS5', 'Xbox'])).toBe('PC, PS5 y Xbox')
    expect(formatList(['PC'])).toBe('PC')
    expect(formatList([])).toBe('')
  })

  it('formats a release date as «4 de diciembre» without shifting the day', () => {
    expect(formatReleaseDate('2026-12-04')).toBe('4 de diciembre')
    expect(formatReleaseDate('2027-01-01')).toBe('1 de enero')
  })

  it('labels a season with its year', () => {
    expect(getSeasonLabel('fall', 2026)).toBe('Otoño 2026')
  })

  it('computes the season that follows, crossing the year after fall', () => {
    expect(getNextSeason('fall', 2026)).toEqual({ season: 'winter', year: 2027 })
    expect(getNextSeason('winter', 2027)).toEqual({ season: 'spring', year: 2027 })
    expect(getNextSeason('summer', 2027)).toEqual({ season: 'fall', year: 2027 })
  })

  it('names the month in which each season starts', () => {
    expect(getSeasonStartMonth('winter')).toBe('enero')
    expect(getSeasonStartMonth('spring')).toBe('abril')
    expect(getSeasonStartMonth('summer')).toBe('julio')
    expect(getSeasonStartMonth('fall')).toBe('octubre')
  })

  it('computes the current season in Madrid time', () => {
    expect(getSeasonForDate(new Date('2026-12-17T10:00:00Z'))).toEqual({
      season: 'fall',
      year: 2026,
    })
    // 23:30 UTC del 31 de diciembre ya es 1 de enero en Madrid.
    expect(getSeasonForDate(new Date('2026-12-31T23:30:00Z'))).toEqual({
      season: 'winter',
      year: 2027,
    })
    expect(getSeasonForDate(new Date('2026-12-31T22:30:00Z'))).toEqual({
      season: 'fall',
      year: 2026,
    })
  })
})
