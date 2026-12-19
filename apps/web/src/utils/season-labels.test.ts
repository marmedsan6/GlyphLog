import { describe, expect, it } from 'vitest'
import { getSeasonLabel, SEASON_LABELS, SEASON_OPTIONS } from './season-labels'

describe('season-labels', () => {
  it('translates every AniList season', () => {
    expect(SEASON_LABELS).toEqual({
      winter: 'Invierno',
      spring: 'Primavera',
      summer: 'Verano',
      fall: 'Otoño',
    })
  })

  it('lists the seasons in calendar order for the selector', () => {
    expect(SEASON_OPTIONS.map((option) => option.value)).toEqual([
      'winter',
      'spring',
      'summer',
      'fall',
    ])
  })

  it('adds the year when there is one', () => {
    expect(getSeasonLabel('fall', 2026)).toBe('Otoño 2026')
    expect(getSeasonLabel('winter', 2027)).toBe('Invierno 2027')
  })

  it('shows only the season without a year', () => {
    expect(getSeasonLabel('spring', null)).toBe('Primavera')
    expect(getSeasonLabel('summer')).toBe('Verano')
  })
})
