import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { Toaster } from '@/components/ui/toaster'
import { useAuthStore } from '@/stores/auth.store'
import { makeContinuing, makeHomeMe } from '@/test/fixtures/home'
import { makeProfile } from '@/test/fixtures/profile'
import {
  callsTo,
  mockGetProfile,
  mockUpdateProfile,
  renderHome,
  routes,
  seasonLoaded,
  setupHomeApi,
} from '@/test/home-page-harness'
import type { EntryType } from '@/types'

vi.mock('@/lib/api-client')
vi.mock('@/services/entry.service')
vi.mock('@/services/profile.service')
vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: '', glyphaiEnabled: false },
}))

const heading = (name: string) => screen.queryByRole('heading', { name })

// La cuenta guarda lo último que se le manda, como el servidor.
function serveAccount(hidden: EntryType[] = []): void {
  let account = makeProfile({ hidden_types: hidden })
  mockGetProfile.mockImplementation(async () => account)
  mockUpdateProfile.mockImplementation(async (changes) => {
    account = { ...account, hidden_types: changes.hidden_types ?? account.hidden_types }
    return account
  })
}

async function openDialog(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole('button', { name: 'Elegir qué me interesa' }))
  return within(screen.getByRole('dialog', { name: '¿Qué te interesa?' }))
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] })
  vi.setSystemTime(new Date(2026, 11, 17, 12, 0))
  setupHomeApi()
  serveAccount()
})

afterEach(() => {
  vi.useRealTimers()
  useAuthStore.setState({ isAuthenticated: false })
})

describe('Ocultar tipos en Inicio', () => {
  it('sin anime se van la temporada, sus cifras y «Para ti», y queda «Sigues viendo»', async () => {
    routes['home/me'] = () => makeHomeMe({ continuing: [makeContinuing({ type: 'anime' })] })
    renderHome({ authenticated: true, hidden: ['anime', 'movie'] })

    expect(await screen.findByText('Herbal Diaries', { selector: 'p' })).toBeInTheDocument()
    expect(heading('Estrenos de series')).toBeInTheDocument()
    expect(heading('Lo que más se lee')).toBeInTheDocument()
    expect(heading('Tu ritmo')).toBeInTheDocument()
    for (const name of [
      'Temporada de anime',
      'La temporada en cifras',
      'Para ti',
      'Estrenos de películas',
    ]) {
      expect(heading(name)).not.toBeInTheDocument()
    }
    expect(callsTo('/discover/anime-season')).toHaveLength(0)
    expect(callsTo('/home/for-you')).toHaveLength(0)
  })

  it('apagar un tipo lo quita al momento y lo guarda en la cuenta', async () => {
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    await seasonLoaded()
    const dialog = await openDialog(user)
    expect(dialog.getAllByRole('switch').map((item) => item.textContent)).toEqual([
      'Anime',
      'Manga',
      'Juegos',
      'Series',
      'Películas',
    ])

    // La respuesta tarda: la pantalla no la espera.
    mockUpdateProfile.mockImplementationOnce(() => new Promise(() => undefined))
    await user.click(dialog.getByRole('switch', { name: 'Manga' }))
    expect(dialog.getByRole('switch', { name: 'Manga' })).toHaveAttribute('aria-checked', 'false')
    expect(screen.queryByText('Lo que más se lee')).not.toBeInTheDocument()
    expect(mockUpdateProfile).toHaveBeenCalledWith({ hidden_types: ['manga'] })
  })

  it('dos cambios seguidos se guardan en orden y gana el último', async () => {
    const user = userEvent.setup()
    renderHome({ authenticated: true })
    const dialog = await openDialog(user)
    await user.click(dialog.getByRole('switch', { name: 'Manga' }))
    await user.click(dialog.getByRole('switch', { name: 'Juegos' }))
    await user.click(dialog.getByRole('switch', { name: 'Manga' }))

    await waitFor(() => expect(mockUpdateProfile).toHaveBeenCalledTimes(3))
    expect(mockUpdateProfile.mock.calls.map(([changes]) => changes.hidden_types)).toEqual([
      ['manga'],
      ['manga', 'game'],
      ['game'],
    ])
    await user.click(dialog.getByRole('button', { name: 'Listo' }))
    await waitFor(() => expect(heading('Lo que más se lee')).toBeInTheDocument())
    expect(heading('Los juegos más esperados')).not.toBeInTheDocument()
  })

  it('el último encendido no se puede apagar', async () => {
    const user = userEvent.setup()
    render(<Toaster />)
    renderHome({ authenticated: true, hidden: ['anime', 'manga', 'game', 'series'] })
    const dialog = await openDialog(user)
    await user.click(dialog.getByRole('switch', { name: 'Películas' }))
    expect(dialog.getByRole('switch', { name: 'Películas' })).toHaveAttribute(
      'aria-checked',
      'true'
    )
    expect(mockUpdateProfile).not.toHaveBeenCalled()
    expect(await screen.findByText('Deja al menos uno encendido')).toBeInTheDocument()
  })

  it('si no se puede guardar, vuelve a como estaba', async () => {
    const user = userEvent.setup()
    mockUpdateProfile.mockRejectedValueOnce(new Error('Fallo'))
    renderHome({ authenticated: true })
    const dialog = await openDialog(user)
    await user.click(dialog.getByRole('switch', { name: 'Juegos' }))
    await waitFor(() =>
      expect(dialog.getByRole('switch', { name: 'Juegos' })).toHaveAttribute('aria-checked', 'true')
    )
  })
})
