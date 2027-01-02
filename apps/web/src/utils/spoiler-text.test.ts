import { describe, expect, it } from 'vitest'
import { hasContent, splitSpoilers, toggleSpoiler } from './spoiler-text'

describe('splitSpoilers', () => {
  it('separa lo tapado de lo visible', () => {
    expect(splitSpoilers('Al final ||muere\nAce|| y ||ya||.')).toEqual([
      { text: 'Al final ', hidden: false },
      { text: 'muere\nAce', hidden: true },
      { text: ' y ', hidden: false },
      { text: 'ya', hidden: true },
      { text: '.', hidden: false },
    ])
  })

  it('deja como texto una marca sin pareja', () => {
    expect(splitSpoilers('a || b')).toEqual([{ text: 'a || b', hidden: false }])
  })
})

describe('toggleSpoiler', () => {
  const select = (text: string, part: string) => {
    const start = text.indexOf(part)
    return { text, start, end: start + part.length }
  }

  it('tapa lo seleccionado sin los espacios de los lados y lo destapa con otro toque', () => {
    const covered = toggleSpoiler(select('Al final muere Ace.', ' muere Ace'))
    expect(covered?.text).toBe('Al final ||muere Ace||.')
    expect(covered && toggleSpoiler(covered)?.text).toBe('Al final muere Ace.')
  })

  it('une los trozos que ya estaban tapados dentro de la selección', () => {
    const text = 'uno ||dos|| tres'
    expect(toggleSpoiler({ text, start: 0, end: text.length })?.text).toBe('||uno dos tres||')
  })

  it('no hace nada sin selección', () => {
    expect(toggleSpoiler({ text: 'hola', start: 2, end: 2 })).toBeNull()
    expect(toggleSpoiler({ text: 'a  b', start: 1, end: 3 })).toBeNull()
  })
})

it('hasContent no cuenta las marcas', () => {
  expect(hasContent('|| ||')).toBe(false)
  expect(hasContent('||sí||')).toBe(true)
})
