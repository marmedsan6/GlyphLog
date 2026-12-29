import { beforeEach, describe, expect, it } from 'vitest'
import {
  COLLAPSED_SECTIONS_KEY,
  readCollapsedSections,
  writeCollapsedSections,
} from './collapsed-sections'

describe('secciones plegadas', () => {
  beforeEach(() => localStorage.clear())

  it('se recuerdan en el navegador', () => {
    writeCollapsedSections(['completed', 'dropped'])
    expect(readCollapsedSections()).toEqual(['completed', 'dropped'])
  })

  it.each(['no es json', '{"a":1}', '["otra"]'])('aguanta basura: %s', (stored) => {
    localStorage.setItem(COLLAPSED_SECTIONS_KEY, stored)
    expect(readCollapsedSections()).toEqual([])
  })
})
