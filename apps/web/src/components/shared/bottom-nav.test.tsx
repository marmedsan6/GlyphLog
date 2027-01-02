import { describe, expect, it } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { BottomNav } from './bottom-nav'

function renderAt(path: string) {
  render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route path="*" element={<BottomNav />} />
      </Routes>
    </MemoryRouter>
  )
  return within(screen.getByRole('navigation', { name: 'Navegación inferior' }))
}

describe('BottomNav', () => {
  it('lleva a los seis destinos de uso diario en el mismo orden', () => {
    const nav = renderAt('/')

    const labels = nav.getAllByRole('link').map((link) => link.textContent)
    expect(labels).toEqual(['Inicio', 'Colección', 'Añadir', 'Comunidad', 'GlyphAI', 'Perfil'])
    expect(nav.getByRole('link', { name: 'Añadir' })).toHaveAttribute('href', '/entries/new')
    expect(nav.getByRole('link', { name: 'Colección' })).toHaveAttribute('href', '/collection')
  })

  it('marca el destino en el que estás y solo ese', () => {
    const nav = renderAt('/collection')

    expect(nav.getByRole('link', { name: 'Colección' })).toHaveAttribute('aria-current', 'page')
    expect(nav.getByRole('link', { name: 'Inicio' })).not.toHaveAttribute('aria-current')
  })

  it('no da Inicio por activo dentro de la biblioteca', () => {
    const nav = renderAt('/collection')

    // `end` en Inicio: si faltara, cualquier ruta colgaría de «/».
    expect(nav.getByRole('link', { name: 'Inicio' })).not.toHaveAttribute('aria-current', 'page')
  })
})
