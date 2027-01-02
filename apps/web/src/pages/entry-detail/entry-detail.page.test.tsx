import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor, act, fireEvent } from '@testing-library/react'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { AxiosError, type AxiosResponse } from 'axios'
import { QueryClientProvider } from '@tanstack/react-query'
import { EntryDetailPage } from './entry-detail.page'
import * as entryService from '@/services/entry.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { Toaster } from '@/components/ui/toaster'
import { emptyDetails } from '@/test/entry-details'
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
const mockCorrectEntry = vi.mocked(entryService.correctEntry)
const mockResetProgress = vi.mocked(entryService.resetProgress)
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
    seasons: null,
    external_source: null,
    external_id: null,
    progress_unit: 'episodes',
    progress_total: 28,
    current_progress: 17,
    release_status: 'finished',
    has_history: false,
    is_favorite: false,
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
    vi.mocked(entryService.getEntryDetails).mockResolvedValue(emptyDetails())
  })

  async function loadPage(overrides: Partial<EntryResponse> = {}) {
    renderPage('/entries/entry-1', overrides)
    await screen.findByRole('heading', { level: 1, name: overrides.title ?? 'One Piece' })
  }

  function sentBody() {
    return mockUpdateEntry.mock.calls.map(([, body]) => body)
  }

  it('shows the tracking ready to change, without an edit form', async () => {
    await loadPage()

    expect(screen.getByRole('button', { name: 'Viendo' })).toHaveAttribute('aria-pressed', 'true')
    expect(screen.getByLabelText('Progreso')).toHaveValue('17')
    expect(screen.getByLabelText('Tu nota')).toHaveValue('9,5')
    expect(screen.getByLabelText('Notas privadas')).toHaveValue('Notas de prueba')
    expect(screen.getByText('Anime · Viendo · 1999')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Editar' })).not.toBeInTheDocument()
  })

  it('saves a status change at once and undoes it from the toast', async () => {
    mockUpdateEntry.mockImplementation(async (_id, body) =>
      makeEntry({ status: body.status ?? 'watching', updated_at: '2024-01-03T00:00:00Z' })
    )
    await loadPage()

    fireEvent.click(screen.getByRole('button', { name: 'Pausado' }))
    fireEvent.click(await screen.findByRole('button', { name: 'Deshacer' }))

    await waitFor(() => expect(mockUpdateEntry).toHaveBeenCalledTimes(2))
    expect(sentBody()[0]).toMatchObject({
      status: 'on_hold',
      expected_updated_at: '2024-01-02T00:00:00Z',
    })
    expect(sentBody()[1]).toMatchObject({
      status: 'watching',
      expected_updated_at: '2024-01-03T00:00:00Z',
    })
  })

  it('sends only the new progress', async () => {
    mockUpdateEntry.mockResolvedValue(makeEntry({ current_progress: 18 }))
    await loadPage()

    fireEvent.click(screen.getByRole('button', { name: 'Sumar progreso' }))

    await waitFor(() => expect(mockUpdateEntry).toHaveBeenCalled())
    expect(sentBody()[0]).toEqual({
      current_progress: 18,
      expected_updated_at: '2024-01-02T00:00:00Z',
    })
  })

  it('keeps the notes being written when leaving the page', async () => {
    mockUpdateEntry.mockResolvedValue(makeEntry({ notes: 'A medias' }))
    await loadPage()

    fireEvent.change(screen.getByLabelText('Notas privadas'), { target: { value: 'A medias' } })
    fireEvent.click(screen.getByRole('button', { name: 'Volver' }))

    await waitFor(() => expect(mockUpdateEntry).toHaveBeenCalled())
    expect(screen.getByTestId('collection-page')).toBeInTheDocument()
    expect(sentBody()[0]).toMatchObject({ notes: 'A medias' })
  })

  async function openCorrection(overrides: Partial<EntryResponse> = {}) {
    await loadPage(overrides)
    fireEvent.click(screen.getByTestId('edit-button'))
    await screen.findByText('Corregir datos', { selector: 'h3, div' })
  }

  function submitCorrection() {
    fireEvent.submit(screen.getByRole('button', { name: 'Guardar cambios' }).closest('form')!)
  }

  it('corrects the data without touching the tracking', async () => {
    mockCorrectEntry.mockResolvedValue(makeEntry({ title: 'One Piece updated' }))
    await openCorrection()

    expect(screen.queryByLabelText(/Puntuación/)).not.toBeInTheDocument()
    expect(screen.queryByLabelText('Notas privadas')).not.toBeInTheDocument()

    fireEvent.change(screen.getByLabelText('Título'), { target: { value: 'One Piece updated' } })
    submitCorrection()

    await waitFor(() => expect(mockCorrectEntry).toHaveBeenCalled())
    expect(mockCorrectEntry.mock.calls[0][1]).toEqual({ title: 'One Piece updated' })
    expect((await screen.findAllByText('Entrada actualizada')).length).toBeGreaterThan(0)
  })

  it('shows error toast when a correction fails', async () => {
    mockCorrectEntry.mockRejectedValue(new Error('Update failed'))
    await openCorrection()

    fireEvent.change(screen.getByLabelText('Año'), { target: { value: '2000' } })
    submitCorrection()

    expect((await screen.findAllByText('Error al guardar')).length).toBeGreaterThan(0)
  })

  it('asks to restart the progress when the new type clashes with the history', async () => {
    mockCorrectEntry
      .mockRejectedValueOnce(
        new AxiosError('conflicto', 'ERR', undefined, undefined, { status: 409 } as AxiosResponse)
      )
      .mockResolvedValue(makeEntry({ type: 'manga' }))
    mockResetProgress.mockResolvedValue(makeEntry({ current_progress: 0 }))
    vi.mocked(entryService.getProgressHistory).mockResolvedValue({
      events: [],
      has_more: false,
      next_cursor: null,
    })
    await openCorrection({ has_history: true })

    // El select de tipo usa su propio id y su etiqueta no queda asociada.
    fireEvent.change(document.getElementById('type')!, { target: { value: 'manga' } })
    submitCorrection()
    fireEvent.click(await screen.findByRole('button', { name: 'Reiniciar y guardar' }))

    await waitFor(() => expect(mockCorrectEntry).toHaveBeenCalledTimes(2))
    expect(mockResetProgress).toHaveBeenCalledWith(
      'entry-1',
      expect.objectContaining({ new_type: 'manga' })
    )
  })

  it('opens delete confirmation dialog and redirects after delete', async () => {
    mockDeleteEntry.mockResolvedValue(undefined)

    renderPage()

    await screen.findByRole('heading', { level: 1, name: 'One Piece' })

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
    renderPage('/entries/entry-1?tab=datos', { season: 'fall', year: 2026 })

    const label = await screen.findByText('Temporada')
    expect(label.parentElement).toHaveTextContent('Otoño 2026')
  })

  it('shows a dash when an anime has no season', async () => {
    renderPage('/entries/entry-1?tab=datos', { season: null })

    const label = await screen.findByText('Temporada')
    expect(label.parentElement).toHaveTextContent('—')
  })

  it('does not show the season block for a manga', async () => {
    renderPage('/entries/entry-1?tab=datos', { type: 'manga', title: 'Berserk' })

    await screen.findByRole('heading', { level: 1, name: 'Berserk' })
    expect(screen.queryByText('Temporada')).not.toBeInTheDocument()
  })

  it('edits the season of an anime and sends it', async () => {
    mockCorrectEntry.mockResolvedValue(makeEntry())
    await openCorrection({ season: 'fall', year: 2026 })

    const season = screen.getByLabelText('Temporada')
    expect(season).toHaveValue('fall')
    expect(screen.getByRole('option', { name: 'Sin temporada' })).toBeInTheDocument()

    fireEvent.change(season, { target: { value: 'spring' } })
    submitCorrection()

    await waitFor(() => expect(mockCorrectEntry).toHaveBeenCalled())
    expect(mockCorrectEntry.mock.calls[0][1]).toEqual({ season: 'spring' })
  })

  it('sends season null when «Sin temporada» is chosen', async () => {
    mockCorrectEntry.mockResolvedValue(makeEntry())
    await openCorrection({ season: 'fall' })

    fireEvent.change(screen.getByLabelText('Temporada'), { target: { value: '' } })
    submitCorrection()

    await waitFor(() => expect(mockCorrectEntry).toHaveBeenCalled())
    expect(mockCorrectEntry.mock.calls[0][1]).toHaveProperty('season', null)
  })

  it('hides the season selector after changing the type to manga', async () => {
    mockCorrectEntry.mockResolvedValue(makeEntry({ type: 'manga' }))
    await openCorrection({ season: 'fall' })

    fireEvent.change(document.getElementById('type')!, { target: { value: 'manga' } })

    expect(screen.queryByLabelText('Temporada')).not.toBeInTheDocument()

    submitCorrection()

    await waitFor(() => expect(mockCorrectEntry).toHaveBeenCalled())
    expect(mockCorrectEntry.mock.calls[0][1]).toMatchObject({ type: 'manga' })
    expect(mockCorrectEntry.mock.calls[0][1]).not.toHaveProperty('season')
  })

  it('renders error state when entry fails to load', async () => {
    mockGetEntry.mockRejectedValue(new Error('Load failed'))

    renderPage()

    await waitFor(() => {
      expect(screen.getByText('Load failed')).toBeInTheDocument()
    })
  })
})
