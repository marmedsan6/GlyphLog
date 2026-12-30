import { describe, expect, it } from 'vitest'
import { parseLibraryParams, withLibraryParams } from './library-params'

const parse = (query: string) => parseLibraryParams(new URLSearchParams(query))

describe('parámetros de la biblioteca', () => {
  it('respeta los enlaces antiguos', () => {
    expect(parse('type=manga&search=Ber&sort_by=title&sort_order=asc&page=3')).toEqual({
      type: 'manga',
      status: null,
      search: 'Ber',
      sortBy: 'title',
      sortOrder: 'asc',
      hasExplicitSort: true,
    })
  })

  it('ignora valores desconocidos', () => {
    expect(parse('type=movie&status=watching')).toMatchObject({ type: 'movie', status: null })
    expect(parse('type=podcast&status=plan&sort_by=x&sort_order=y')).toEqual({
      type: null,
      status: null,
      search: '',
      sortBy: 'created_at',
      sortOrder: 'desc',
      hasExplicitSort: false,
    })
  })

  it('cambia un filtro sin perder los demás y descarta la página', () => {
    const next = withLibraryParams(new URLSearchParams('type=anime&search=a&page=2'), {
      status: 'on_hold',
      search: null,
    })
    expect(next.toString()).toBe('type=anime&status=on_hold')
  })
})
