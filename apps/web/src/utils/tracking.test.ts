import { describe, expect, it } from 'vitest'
import {
  formatShortProgress,
  getNextStep,
  getProgressPercent,
  isUpToDate,
  parseProgressInput,
  parseRatingInput,
  type ProgressSource,
} from './tracking'

const anime: ProgressSource = {
  type: 'anime',
  status: 'watching',
  progress_unit: 'episodes',
  progress_total: 28,
  current_progress: 17,
  release_status: null,
}
const game: ProgressSource = {
  type: 'game',
  status: 'watching',
  progress_unit: 'hours',
  progress_total: 22,
  current_progress: 14.5,
}

describe('getNextStep', () => {
  it.each([
    ['anime', anime, { kind: 'advance', value: 18, label: 'Visto el 18' }],
    [
      'manga sin total',
      { ...anime, type: 'manga', progress_unit: 'chapters', progress_total: null },
      { kind: 'advance', value: 18, label: 'Leído el 18' },
    ],
    ['juego', game, { kind: 'advance', value: 15, label: '+0,5 h' }],
    [
      'juego por encima de su estimación',
      { ...game, current_progress: 30 },
      { kind: 'advance', value: 30.5, label: '+0,5 h' },
    ],
    [
      'al total en emisión',
      { ...anime, current_progress: 28, release_status: 'ongoing' },
      { kind: 'up-to-date', label: 'Al día' },
    ],
    [
      'al total sin saber si terminó',
      { ...anime, current_progress: 28 },
      { kind: 'complete', label: 'Marcar como completada' },
    ],
    ['completada', { ...anime, status: 'completed' }, { kind: 'completed', label: 'Completado' }],
  ] as [string, ProgressSource, unknown][])('%s', (_name, entry, expected) => {
    expect(getNextStep(entry)).toEqual(expected)
  })
})

describe('presentación', () => {
  it('usa coma decimal y omite el total desconocido', () => {
    expect(formatShortProgress(game)).toBe('14,5 / 22 h')
    expect(formatShortProgress({ ...anime, progress_total: null, current_progress: 1064 })).toBe(
      '1064 ep.'
    )
  })

  it('no hay porcentaje sin total y no pasa de 100', () => {
    expect(getProgressPercent({ ...anime, progress_total: null })).toBeNull()
    expect(getProgressPercent({ ...game, current_progress: 44 })).toBe(100)
  })

  it('«Al día» solo en emisión y en el total', () => {
    expect(isUpToDate({ ...anime, current_progress: 28, release_status: 'ongoing' })).toBe(true)
    expect(isUpToDate({ ...anime, current_progress: 27, release_status: 'ongoing' })).toBe(false)
    expect(isUpToDate({ ...anime, current_progress: 28, release_status: 'finished' })).toBe(false)
  })
})

describe('lectura de números', () => {
  it('anime: enteros y hasta el total', () => {
    expect(parseProgressInput('20', anime)).toEqual({ value: 20 })
    expect(parseProgressInput('2,5', anime)).toEqual({ error: 'Solo números enteros' })
    expect(parseProgressInput('29', anime)).toEqual({ error: 'No puede superar 28' })
    expect(parseProgressInput('-1', anime)).toEqual({ error: 'Escribe un número' })
    expect(parseProgressInput('', anime)).toEqual({ error: 'Escribe un número' })
  })

  it('juegos: decimales con coma y por encima de la estimación', () => {
    expect(parseProgressInput('30,25', game)).toEqual({ value: 30.25 })
    expect(parseProgressInput('1,234', game)).toEqual({ error: 'Máximo dos decimales' })
  })

  it('nota de 1 a 10 con un decimal', () => {
    expect(parseRatingInput('9,5')).toEqual({ value: 9.5 })
    expect(parseRatingInput('11')).toHaveProperty('error')
    expect(parseRatingInput('0')).toHaveProperty('error')
  })
})
