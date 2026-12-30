import { describe, expect, it } from 'vitest'
import { makeContinuing } from '@/test/fixtures/home'
import {
  formatDecimal,
  formatWeekStart,
  getContinuingProgress,
  getContinuingSubtitle,
  getNextEpisodeNotice,
  getPaceLabel,
} from './home-format'

describe('home-format', () => {
  it('formats ratings and amounts without a needless decimal', () => {
    expect(formatDecimal(9)).toBe('9')
    expect(formatDecimal(8.5)).toBe('8,5')
    expect(formatDecimal(2.25)).toBe('2,3')
  })

  it('labels a week by its Monday', () => {
    expect(formatWeekStart('2026-12-07')).toBe('7 dic')
    expect(formatWeekStart('2026-09-28')).toBe('28 sept')
  })

  it('CA-46: describes a week with episodes and, when not zero, chapters and hours', () => {
    const week = { movies: 0, week_start: '2026-12-07', episodes: 10, chapters: 3, hours: 0 }
    expect(getPaceLabel(week)).toBe('Semana del 7 dic: 10 episodios, 3 capítulos')
    expect(getPaceLabel({ ...week, episodes: 1, chapters: 1, hours: 2 })).toBe(
      'Semana del 7 dic: 1 episodio, 1 capítulo, 2 h'
    )
    expect(getPaceLabel({ ...week, episodes: 0, chapters: 0 })).toBe(
      'Semana del 7 dic: 0 episodios'
    )
  })

  it('CA-45: shows the season under anime titles and the type otherwise', () => {
    expect(getContinuingSubtitle(makeContinuing())).toBe('Otoño 2026')
    expect(getContinuingSubtitle(makeContinuing({ year: null }))).toBe('Otoño')
    expect(getContinuingSubtitle(makeContinuing({ season: null }))).toBe('Anime')
    expect(getContinuingSubtitle(makeContinuing({ type: 'manga', season: null }))).toBe('Manga')
    expect(getContinuingSubtitle(makeContinuing({ type: 'game', season: null }))).toBe('Videojuego')
  })

  it('CA-45: writes the progress in the unit of the entry', () => {
    expect(getContinuingProgress(makeContinuing())).toBe('Episodio 10 de 12')
    expect(
      getContinuingProgress(
        makeContinuing({ progress_unit: 'chapters', current_progress: 241, progress_total: null })
      )
    ).toBe('Capítulo 241')
    expect(
      getContinuingProgress(
        makeContinuing({ progress_unit: 'hours', current_progress: 12.5, progress_total: 40 })
      )
    ).toBe('12,5 h de 40 h')
    expect(
      getContinuingProgress(
        makeContinuing({ progress_unit: 'volumes', current_progress: 3, progress_total: 10 })
      )
    ).toBe('Volumen 3 de 10')
    expect(
      getContinuingProgress(
        makeContinuing({ progress_unit: 'percentage', current_progress: 40, progress_total: 100 })
      )
    ).toBe('40 %')
    expect(
      getContinuingProgress(
        makeContinuing({ progress_unit: 'minutes', current_progress: 30, progress_total: 90 })
      )
    ).toBe('30 min de 90 min')
    // EC-19 y unidad sin indicar: la del tipo.
    expect(
      getContinuingProgress(
        makeContinuing({ progress_unit: null, current_progress: null, progress_total: null })
      )
    ).toBe('Episodio 0')
    expect(
      getContinuingProgress(
        makeContinuing({
          type: 'manga',
          progress_unit: null,
          current_progress: 5,
          progress_total: null,
        })
      )
    ).toBe('Capítulo 5')
  })

  it('CA-45: announces an episode airing within 7 days by weekday', () => {
    const now = new Date(2026, 11, 17, 12, 0)
    const at = (date: Date) =>
      makeContinuing({ next_episode: { number: 12, airing_at: date.toISOString() } })

    expect(getNextEpisodeNotice(at(new Date(2026, 11, 18, 12)), now)).toBe('El 12 sale el viernes')
    expect(getNextEpisodeNotice(at(new Date(2026, 11, 20, 9)), now)).toBe('El 12 sale el domingo')
    expect(getNextEpisodeNotice(at(new Date(2026, 11, 24, 13)), now)).toBeNull()
    expect(getNextEpisodeNotice(at(new Date(2026, 11, 17, 11)), now)).toBeNull()
    expect(getNextEpisodeNotice(makeContinuing(), now)).toBeNull()
  })
})
