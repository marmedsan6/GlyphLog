import { describe, expect, it } from 'vitest'
import { formatProposalValue, getProposalFieldLabel } from './proposal-format'

describe('proposal-format', () => {
  it('traduce el estado según el tipo y los géneros conocidos', () => {
    expect(formatProposalValue('manga', 'status', 'watching')).toBe('Leyendo')
    expect(formatProposalValue('anime', 'genres', ['Fantasy', 'Otro'])).toBe('Fantasía, Otro')
  })

  it('dice «vacío» cuando el cambio pone o quita un dato', () => {
    expect(formatProposalValue('anime', 'notes', '')).toBe('vacío')
    expect(formatProposalValue('anime', 'rating', null)).toBe('vacío')
    expect(formatProposalValue('anime', 'genres', [])).toBe('vacío')
  })

  it('no confunde el cero con un dato vacío y muestra los campos desconocidos', () => {
    expect(formatProposalValue('game', 'current_progress', '0')).toBe('0')
    expect(getProposalFieldLabel('rating')).toBe('Nota')
    expect(getProposalFieldLabel('nuevo')).toBe('nuevo')
  })
})
