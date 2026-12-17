import { describe, expect, it, vi } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { AppLayout } from './app-layout'
import { createTestQueryClient } from '@/test/create-test-query-client'

vi.mock('@/services/profile.service')
vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: '', glyphaiEnabled: false },
}))

function renderAt(path: string) {
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route element={<AppLayout />}>
            <Route path="/" element={<p>Portada</p>} />
            <Route path="/collection" element={<p>Colección</p>} />
          </Route>
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>
  )
  // La barra lateral se pinta una vez (escritorio); el cajón móvil está cerrado.
  return within(screen.getByRole('navigation', { name: 'Navegación principal' }))
}

describe('AppLayout', () => {
  it('shows «Inicio» first, linked to / and marked as current on the homepage', () => {
    const nav = renderAt('/')

    const links = nav.getAllByRole('link')
    expect(links[0]).toHaveTextContent('Inicio')
    expect(links[0]).toHaveAttribute('href', '/')
    expect(links[0]).toHaveAttribute('aria-current', 'page')
    expect(nav.getByRole('link', { name: 'Colección' })).not.toHaveAttribute('aria-current')
  })

  it('does not mark «Inicio» as current on other pages', () => {
    const nav = renderAt('/collection')

    expect(nav.getByRole('link', { name: 'Inicio' })).not.toHaveAttribute('aria-current')
    expect(nav.getByRole('link', { name: 'Colección' })).toHaveAttribute('aria-current', 'page')
  })
})
