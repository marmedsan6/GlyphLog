import { describe, expect, it, vi } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom'
import { AppLayout } from './app-layout'
import { getProfile } from '@/services/profile.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { makeProfile } from '@/test/fixtures/profile'

vi.mock('@/services/profile.service')
vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: '', glyphaiEnabled: false },
}))

function FeedbackProbe() {
  return <p>Origen: {(useLocation().state as { from: string }).from}</p>
}

function renderAt(path: string) {
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route element={<AppLayout />}>
            <Route path="/" element={<p>Portada</p>} />
            <Route path="/collection" element={<p>Colección</p>} />
            <Route path="/feedback" element={<FeedbackProbe />} />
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

  it('no queda ningún enlace a Descubrir', () => {
    renderAt('/')
    expect(screen.queryByText('Descubrir')).not.toBeInTheDocument()
    const links = screen.getAllByRole('link').map((link) => link.getAttribute('href'))
    expect(links.some((href) => href?.startsWith('/discover'))).toBe(false)
  })

  it('el menú del perfil abre los mensajes diciendo desde dónde y el buzón solo a quien administra', async () => {
    const user = userEvent.setup()
    vi.mocked(getProfile).mockResolvedValue(makeProfile())
    renderAt('/collection')
    await user.click(screen.getByRole('button', { name: 'Menú de perfil' }))
    expect(screen.queryByRole('menuitem', { name: 'Buzón (solo tú)' })).not.toBeInTheDocument()
    await user.click(screen.getByRole('menuitem', { name: '¿Echas algo en falta?' }))
    expect(screen.getByText('Origen: /collection')).toBeInTheDocument()
  })

  it('quien administra ve el buzón', async () => {
    const user = userEvent.setup()
    vi.mocked(getProfile).mockResolvedValue(makeProfile({ is_admin: true }))
    renderAt('/')
    await user.click(screen.getByRole('button', { name: 'Menú de perfil' }))
    expect(await screen.findByRole('menuitem', { name: 'Buzón (solo tú)' })).toBeInTheDocument()
  })
})
