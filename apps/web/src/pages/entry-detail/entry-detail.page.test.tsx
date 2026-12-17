import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor, act, fireEvent } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { QueryClientProvider } from '@tanstack/react-query'
import { EntryDetailPage } from './entry-detail.page'
import * as entryService from '@/services/entry.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { Toaster } from '@/components/ui/toaster'
import type { EntryResponse } from '@/types'

vi.mock('@/services/entry.service')

vi.mock('@/lib/env', () => ({
  env: {
    apiUrl: 'http://localhost:8000/api/v1',
    apiBaseUrl: 'http://localhost:8000',
  },
}))

const mockGetEntry = vi.mocked(entryService.getEntry)
const mockUpdateEntry = vi.mocked(entryService.updateEntry)
const mockDeleteEntry = vi.mocked(entryService.deleteEntry)

function makeEntry(overrides: Partial<EntryResponse> = {}): EntryResponse {
  return {
    id: 'entry-1',
    user_id: 'user-1',
    title: 'One Piece',
    type: 'anime',
    status: 'watching',
    rating: 9.5,
    year: 1999,
    notes: 'Notas de prueba',
    cover_image: null,
    genres: null,
    season: null,
    external_source: null,
    external_id: null,
    progress_unit: null,
    progress_total: null,
    current_progress: null,
    has_history: false,
    created_at: '2024-01-01T00:00:00Z',
    updated_at: '2024-01-02T00:00:00Z',
    ...overrides,
  }
}

function renderPage(initialEntry = '/entries/entry-1', entryOverrides?: Partial<EntryResponse>) {
  const queryClient = createTestQueryClient()

  if (entryOverrides) {
    mockGetEntry.mockResolvedValue(makeEntry(entryOverrides))
  }

  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={[initialEntry]}>
        <Routes>
          <Route path="/entries/:id" element={<EntryDetailPage />} />
          <Route path="/collection" element={<div data-testid="collection-page">Colección</div>} />
        </Routes>
        <Toaster />
      </MemoryRouter>
    </QueryClientProvider>
  )
}

describe('EntryDetailPage', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    mockGetEntry.mockResolvedValue(makeEntry())
  })

  it('renders entry details in read mode', async () => {
    renderPage()

    await waitFor(() => {
      expect(screen.getByText('One Piece')).toBeInTheDocument()
    })

    expect(screen.getByText('Anime · Viendo')).toBeInTheDocument()
    expect(screen.getByText('9.5')).toBeInTheDocument()
    expect(screen.getByText('1999')).toBeInTheDocument()
    expect(screen.getByText('Notas de prueba')).toBeInTheDocument()
    expect(screen.getByTestId('edit-button')).toBeInTheDocument()
    expect(screen.getByTestId('delete-button')).toBeInTheDocument()
  })

  it('switches to edit mode when clicking edit button', async () => {
    renderPage()

    await waitFor(() => {
      expect(screen.getByText('One Piece')).toBeInTheDocument()
    })

    act(() => {
      screen.getByTestId('edit-button').click()
    })

    await waitFor(() => {
      expect(screen.getByText('Editar entrada')).toBeInTheDocument()
    })

    expect(screen.getByLabelText('Título')).toHaveValue('One Piece')
    expect(screen.getByLabelText(/Puntuación/)).toHaveValue(9.5)
    expect(screen.getByLabelText('Año')).toHaveValue(1999)
  })

  it('returns to read mode when clicking cancel', async () => {
    renderPage()

    await waitFor(() => {
      expect(screen.getByText('One Piece')).toBeInTheDocument()
    })

    act(() => {
      screen.getByTestId('edit-button').click()
    })

    await waitFor(() => {
      expect(screen.getByText('Editar entrada')).toBeInTheDocument()
    })

    act(() => {
      screen.getByRole('button', { name: 'Cancelar' }).click()
    })

    await waitFor(() => {
      expect(screen.getByText('One Piece')).toBeInTheDocument()
    })
  })

  it('submits updated values and shows success toast', async () => {
    mockUpdateEntry.mockResolvedValue(makeEntry({ title: 'One Piece updated' }))

    renderPage()

    await waitFor(() => {
      expect(screen.getByText('One Piece')).toBeInTheDocument()
    })

    act(() => {
      screen.getByTestId('edit-button').click()
    })

    await waitFor(() => {
      expect(screen.getByLabelText('Título')).toBeInTheDocument()
    })

    const titleInput = screen.getByLabelText('Título')
    fireEvent.change(titleInput, { target: { value: 'One Piece updated' } })

    fireEvent.submit(screen.getByRole('button', { name: 'Guardar cambios' }).closest('form')!)

    await waitFor(() => {
      expect(mockUpdateEntry).toHaveBeenCalled()
    })

    const [, firstCallArgs] = mockUpdateEntry.mock.calls[0]
    expect(firstCallArgs).toMatchObject({
      title: 'One Piece updated',
      type: 'anime',
      status: 'watching',
    })

    await waitFor(() => {
      expect(screen.getByText('Entrada actualizada')).toBeInTheDocument()
    })
  })

  it('shows error toast when update fails', async () => {
    mockUpdateEntry.mockRejectedValue(new Error('Update failed'))

    renderPage()

    await waitFor(() => {
      expect(screen.getByText('One Piece')).toBeInTheDocument()
    })

    act(() => {
      screen.getByTestId('edit-button').click()
    })

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Guardar cambios' })).toBeInTheDocument()
    })

    fireEvent.submit(screen.getByRole('button', { name: 'Guardar cambios' }).closest('form')!)

    await waitFor(() => {
      expect(screen.getByText('Error al guardar')).toBeInTheDocument()
    })
  })

  it('opens delete confirmation dialog and redirects after delete', async () => {
    mockDeleteEntry.mockResolvedValue(undefined)

    renderPage()

    await waitFor(() => {
      expect(screen.getByText('One Piece')).toBeInTheDocument()
    })

    act(() => {
      screen.getByTestId('delete-button').click()
    })

    await waitFor(() => {
      expect(screen.getByText('¿Eliminar entrada?')).toBeInTheDocument()
    })

    act(() => {
      screen.getByRole('button', { name: 'Eliminar' }).click()
    })

    await waitFor(() => {
      expect(mockDeleteEntry.mock.calls[0][0]).toBe('entry-1')
    })

    await waitFor(() => {
      expect(screen.getByTestId('collection-page')).toBeInTheDocument()
    })
  })

  it('shows the season of an anime with its year', async () => {
    renderPage('/entries/entry-1', { season: 'fall', year: 2026 })

    const label = await screen.findByText('Temporada')
    expect(label.parentElement).toHaveTextContent('Otoño 2026')
  })

  it('shows a dash when an anime has no season', async () => {
    renderPage('/entries/entry-1', { season: null })

    const label = await screen.findByText('Temporada')
    expect(label.parentElement).toHaveTextContent('—')
  })

  it('does not show the season block for a manga', async () => {
    renderPage('/entries/entry-1', { type: 'manga', title: 'Berserk' })

    await screen.findByText('Berserk')
    expect(screen.queryByText('Temporada')).not.toBeInTheDocument()
  })

  async function openEditForm(overrides: Partial<EntryResponse>) {
    mockUpdateEntry.mockResolvedValue(makeEntry(overrides))
    renderPage('/entries/entry-1', overrides)
    await screen.findByText(overrides.title ?? 'One Piece')
    act(() => {
      screen.getByTestId('edit-button').click()
    })
    await screen.findByText('Editar entrada')
  }

  function submitEditForm() {
    fireEvent.submit(screen.getByRole('button', { name: 'Guardar cambios' }).closest('form')!)
  }

  it('edits the season of an anime and sends it', async () => {
    await openEditForm({ season: 'fall', year: 2026 })

    const season = screen.getByLabelText('Temporada')
    expect(season).toHaveValue('fall')
    expect(screen.getByRole('option', { name: 'Sin temporada' })).toBeInTheDocument()

    fireEvent.change(season, { target: { value: 'spring' } })
    submitEditForm()

    await waitFor(() => expect(mockUpdateEntry).toHaveBeenCalled())
    expect(mockUpdateEntry.mock.calls[0][1]).toMatchObject({ season: 'spring' })
  })

  it('sends season null when «Sin temporada» is chosen', async () => {
    await openEditForm({ season: 'fall' })

    fireEvent.change(screen.getByLabelText('Temporada'), { target: { value: '' } })
    submitEditForm()

    await waitFor(() => expect(mockUpdateEntry).toHaveBeenCalled())
    expect(mockUpdateEntry.mock.calls[0][1]).toHaveProperty('season', null)
  })

  it('hides the season selector and sends null after changing the type to manga', async () => {
    await openEditForm({ season: 'fall' })

    // El select de tipo usa su propio id y su etiqueta no queda asociada.
    fireEvent.change(document.getElementById('type')!, { target: { value: 'manga' } })

    expect(screen.queryByLabelText('Temporada')).not.toBeInTheDocument()

    submitEditForm()

    await waitFor(() => expect(mockUpdateEntry).toHaveBeenCalled())
    expect(mockUpdateEntry.mock.calls[0][1]).toMatchObject({ type: 'manga', season: null })
  })

  it('renders error state when entry fails to load', async () => {
    mockGetEntry.mockRejectedValue(new Error('Load failed'))

    renderPage()

    await waitFor(() => {
      expect(screen.getByText('Load failed')).toBeInTheDocument()
    })
  })
})
