import { describe, expect, it } from 'vitest'
import { forumSearch, parseForumFilters } from './forum-sections'

const parse = (search: string) => parseForumFilters(new URLSearchParams(search))

describe('filtros del foro en la dirección', () => {
  it('ida y vuelta', () => {
    for (const search of ['', 'section=games', 'mine=true', 'section=questions&sort=recent']) {
      expect(forumSearch(parse(search)).toString()).toBe(search)
    }
  })

  it('lo desconocido cae en lo predeterminado, y «mías» manda sobre la sección', () => {
    expect(parse('section=otra&sort=raro')).toEqual({ section: null, mine: false, sort: 'popular' })
    expect(parse('mine=true&section=games')).toMatchObject({ section: null, mine: true })
  })
})
