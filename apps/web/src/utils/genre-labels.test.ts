import { describe, expect, it } from 'vitest'
import { getGenreLabel } from './genre-labels'

describe('getGenreLabel', () => {
  it('translates the AniList genres of the approved table', () => {
    expect(getGenreLabel('Sci-Fi')).toBe('Ciencia ficción')
    expect(getGenreLabel('Slice of Life')).toBe('Recuentos de la vida')
    expect(getGenreLabel('Mahou Shoujo')).toBe('Mahō shōjo')
    expect(getGenreLabel('Horror')).toBe('Terror')
    expect(getGenreLabel('Action')).toBe('Acción')
  })

  it('shows an unknown genre as it comes', () => {
    expect(getGenreLabel('Kaiju')).toBe('Kaiju')
    expect(getGenreLabel('Role-playing (RPG)')).toBe('Role-playing (RPG)')
  })
})
