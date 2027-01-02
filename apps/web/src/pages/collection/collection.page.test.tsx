import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { QueryClientProvider } from '@tanstack/react-query'
import { CollectionPage } from './collection.page'
import { Toaster } from '@/components/ui/toaster'
import * as entryService from '@/services/entry.service'
import * as listService from '@/services/list.service'
import { getProfile } from '@/services/profile.service'
import { getUserStats } from '@/services/stats.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { makeProfile } from '@/test/fixtures/profile'
import { COLLAPSED_SECTIONS_KEY } from '@/utils/collapsed-sections'
import type { EntryListItem, EntryResponse, EntryStatus } from '@/types'

vi.mock('@/services/entry.service')
vi.mock('@/services/list.service', async (original) => ({
  ...(await original<typeof listService>()),
  setListMember: vi.fn(),
}))
vi.mock('@/services/profile.service')
vi.mock('@/services/stats.service')
vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: 'http://localhost:8000' },
}))

const mockGetEntries = vi.mocked(entryService.getEntries)
const mockUpdateEntry = vi.mocked(entryService.updateEntry)
const mockDeleteEntry = vi.mocked(entryService.deleteEntry)

function makeEntry(id: string, title: string, status: EntryStatus = 'watching'): EntryListItem {
  return {
    id,
    title,
    type: 'anime',
    status,
    rating: null,
    year: null,
    cover_image: null,
    progress_unit: 'episodes',
    progress_total: 28,
    current_progress: 10,
    release_status: 'finished',
    has_history: false,
    is_favorite: false,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  } as EntryListItem
}

let library: EntryListItem[] = []

function serveLibrary(): void {
  mockGetEntries.mockImplementation(async (params) => {
    const entries = library.filter((entry) => entry.status === params?.status)
    const count = (status: EntryStatus) => library.filter((e) => e.status === status).length
    return {
      entries,
      total: entries.length,
      page: 1,
      limit: params?.limit ?? 6,
      total_pages: 1,
      status_counts: {
        watching: count('watching'),
        plan_to_watch: count('plan_to_watch'),
        completed: count('completed'),
        on_hold: count('on_hold'),
        dropped: count('dropped'),
      },
    }
  })
}

function renderPage(path = '/collection') {
  return render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <CollectionPage />
        <Toaster />
      </MemoryRouter>
    </QueryClientProvider>
  )
}

function requestedStatuses(): (string | null | undefined)[] {
  return mockGetEntries.mock.calls.map(([params]) => params?.status)
}

beforeEach(() => {
  vi.clearAllMocks()
  window.localStorage.clear()
  library = [
    makeEntry('a', 'Frieren'),
    makeEntry('b', 'Dandadan'),
    makeEntry('c', 'Monster', 'completed'),
  ]
  serveLibrary()
  vi.mocked(getProfile).mockResolvedValue(makeProfile())
})

describe('CollectionPage', () => {
  it('esconde el filtro de un tipo apagado solo si no hay ninguna obra suya', async () => {
    vi.mocked(getProfile).mockResolvedValue(makeProfile({ hidden_types: ['anime', 'manga'] }))
    vi.mocked(getUserStats).mockResolvedValue({
      by_type: { anime: 3, manga: 0, game: 0, series: 0, movie: 0 },
    } as never)
    renderPage()
    const filters = within(await screen.findByRole('group', { name: 'Filtrar por tipo' }))
    await waitFor(() =>
      expect(filters.queryByRole('button', { name: 'Manga' })).not.toBeInTheDocument()
    )
    expect(filters.getAllByRole('button').map((button) => button.textContent)).toEqual([
      'Todos',
      'Anime',
      'Juego',
      'Serie',
      'Película',
    ])
  })

  it('suma cinco toques seguidos con un solo aviso que deshace los cinco', async () => {
    let saved = { ...library[0] } as EntryResponse
    let tick = 0
    mockUpdateEntry.mockImplementation(async (_id, body) => {
      const changes = { ...body }
      delete changes.expected_updated_at
      tick += 1
      saved = {
        ...saved,
        ...(changes as Partial<EntryResponse>),
        updated_at: `2026-01-02T00:00:0${tick}Z`,
      }
      library = [saved as EntryListItem, ...library.slice(1)]
      return saved
    })
    renderPage()
    await screen.findByRole('button', { name: 'Visto el 11: Frieren' })

    for (let tap = 0; tap < 5; tap += 1) {
      fireEvent.click(screen.getByRole('button', { name: /^Visto el \d+: Frieren$/ }))
    }

    await screen.findByRole('button', { name: 'Visto el 16: Frieren' })
    await waitFor(() => expect(saved.current_progress).toBe(15))
    // El primer toque sale solo; los otros cuatro, juntos cuando responde.
    expect(mockUpdateEntry).toHaveBeenCalledTimes(2)
    const undo = await screen.findAllByRole('button', { name: 'Deshacer' })
    expect(undo).toHaveLength(1)

    fireEvent.click(undo[0])

    await waitFor(() => expect(saved.current_progress).toBe(10))
    expect(mockUpdateEntry.mock.calls.at(-1)?.[1]).toMatchObject({
      current_progress: 10,
      status: 'watching',
    })
  })

  it('cambia el corazón de una obra recién completada que sigue en su sitio, y lo quita', async () => {
    library = [{ ...makeEntry('a', 'Frieren'), current_progress: 28 }]
    mockUpdateEntry.mockImplementation(async (_id, body) => {
      const saved = {
        ...library[0],
        status: body.status ?? 'watching',
        updated_at: '2026-01-02T00:00:00Z',
      }
      library = [saved]
      return saved as EntryResponse
    })
    vi.mocked(listService.setListMember).mockImplementation(async (_list, id, included) => {
      library = library.map((e) => (e.id === id ? { ...e, is_favorite: included } : e))
    })
    // Plegada: la obra no está en ninguna otra lista de la página.
    window.localStorage.setItem(COLLAPSED_SECTIONS_KEY, JSON.stringify(['completed']))
    renderPage()
    const region = () => within(screen.getByRole('region', { name: 'Sigue por aquí' }))
    await screen.findByRole('region', { name: 'Sigue por aquí' })
    fireEvent.click(region().getByRole('button', { name: /^Marcar como completad.: Frieren$/ }))
    await screen.findByRole('button', { name: /^Completado\s*1$/ })

    fireEvent.click(region().getByRole('button', { name: 'Añadir a favoritas: Frieren' }))
    await screen.findByText('En favoritas')
    await waitFor(() =>
      expect(region().getByRole('button', { name: /favoritas: Frieren$/ })).toHaveAccessibleName(
        'Quitar de favoritas: Frieren'
      )
    )

    fireEvent.click(region().getByRole('button', { name: 'Quitar de favoritas: Frieren' }))
    await screen.findByText('Fuera de favoritas')
    expect(listService.setListMember).toHaveBeenLastCalledWith('favorites', 'a', false)
    await waitFor(() =>
      expect(region().getByRole('button', { name: /favoritas: Frieren$/ })).toHaveAccessibleName(
        'Añadir a favoritas: Frieren'
      )
    )
  })

  it('no pide las secciones plegadas y recuerda el plegado', async () => {
    const first = renderPage()
    const toggle = await screen.findByRole('button', { name: /^Completado\s*1$/ })
    await screen.findByText('Monster')

    fireEvent.click(toggle)
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByText('Monster')).not.toBeInTheDocument()
    first.unmount()
    mockGetEntries.mockClear()

    renderPage()

    const restored = await screen.findByRole('button', { name: /^Completado\s*1$/ })
    expect(restored).toHaveAttribute('aria-expanded', 'false')
    expect(requestedStatuses()).toEqual(['watching'])

    fireEvent.click(restored)
    await screen.findByText('Monster')
    expect(requestedStatuses()).toContain('completed')
  })

  it('aplica los filtros de la URL, también los enlaces antiguos', async () => {
    renderPage('/collection?type=anime&search=fri&sort_by=title&page=3')

    await screen.findByRole('button', { name: 'Visto el 11: Frieren' })

    expect(mockGetEntries).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'anime', search: 'fri', status: 'watching' })
    )
    await waitFor(() =>
      expect(mockGetEntries).toHaveBeenCalledWith(
        expect.objectContaining({ status: 'completed', sort_by: 'title', page: 1 })
      )
    )
  })

  it('deja seleccionadas y nombra las que no se pudieron borrar', async () => {
    mockDeleteEntry.mockImplementation(async (id) => {
      if (id === 'b') throw new Error('sin red')
      library = library.filter((entry) => entry.id !== id)
    })
    renderPage()
    await screen.findByRole('button', { name: 'Visto el 11: Frieren' })

    fireEvent.click(screen.getByRole('button', { name: 'Seleccionar' }))
    fireEvent.click(screen.getByRole('checkbox', { name: 'Frieren' }))
    fireEvent.click(screen.getByRole('checkbox', { name: 'Dandadan' }))
    fireEvent.click(screen.getByRole('button', { name: 'Borrar' }))
    expect(mockDeleteEntry).not.toHaveBeenCalled()
    fireEvent.click(
      within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Eliminar' })
    )

    expect(await screen.findByText('Dandadan: sin red')).toBeInTheDocument()
    expect(screen.getByRole('checkbox', { name: 'Dandadan' })).toBeChecked()
    await waitFor(() =>
      expect(screen.queryByRole('checkbox', { name: 'Frieren' })).not.toBeInTheDocument()
    )
  })
})
