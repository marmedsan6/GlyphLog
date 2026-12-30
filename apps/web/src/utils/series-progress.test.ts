import { describe, expect, it } from 'vitest'
import { episodeLabel, formatSeriesProgress } from './series-progress'
import { getNextStep, parseProgressInput } from './tracking'
import { getStatusLabel, getTypeLabel } from './entry-labels'
import { statusesFor } from './library-params'
import type { EntryType } from '@/types'

const seasons = [
  { number: 1, episodes: 10, aired: 10 },
  { number: 2, episodes: 10, aired: 4 },
  { number: 3, episodes: 0, aired: 0 },
]

describe('Progreso de series', () => {
  it('muestra la posición acumulada y conserva el episodio sin temporadas', () => {
    expect(formatSeriesProgress(14, seasons)).toBe('T2, ep. 4 de 10')
    expect(formatSeriesProgress(14, null)).toBe('ep. 14')
    expect(episodeLabel(10, seasons)).toBe('T1, ep. 10')
    expect(episodeLabel(11, [seasons[0], seasons[2]])).toBe('T3, ep. 1')
    expect(episodeLabel(11, seasons)).toBe('T2, ep. 1')
  })

  it('solo salta a una temporada ya estrenada', () => {
    expect(formatSeriesProgress(10, seasons)).toBe('T2, ep. 0 de 10')
    expect(formatSeriesProgress(10, [seasons[0], seasons[2]])).toBe('T1, ep. 10 de 10')
    expect(formatSeriesProgress(10, [seasons[0], { ...seasons[1], aired: 0 }])).toBe(
      'T1, ep. 10 de 10'
    )
  })

  it('frena el avance y la escritura al llegar al último emitido', () => {
    const entry = { type: 'series', status: 'watching', seasons, current_progress: 14 } as const
    expect(getNextStep(entry).label).toBe('Al día')
    expect(parseProgressInput('15', entry)).toHaveProperty('error')
    expect(parseProgressInput('14', entry)).toEqual({ value: 14 })
  })
})

describe('Estados por tipo', () => {
  it('solo admite tres estados en películas', () => {
    expect(statusesFor('movie').map((s) => getStatusLabel('movie', s))).toEqual([
      'Planeo ver',
      'Vista',
      'Abandonada',
    ])
    expect(statusesFor('series')).toHaveLength(5)
    expect(getStatusLabel('series', 'watching')).toBe('Viendo')
  })
  it('acepta un tipo futuro sin romper la pantalla', () => {
    const type = 'podcast' as EntryType
    expect(getTypeLabel(type)).toBe('Otro')
    expect(getStatusLabel(type, 'completed')).toBe('Completado')
  })
})
