import { describe, expect, it, vi, beforeEach } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { QueryClientProvider } from '@tanstack/react-query'
import { CreateEntryPage } from './create-entry.page'
import * as entryService from '@/services/entry.service'
import { useExternalSearch } from '@/hooks/useExternalSearch'
import { useGetGamePlaytime } from '@/hooks/useGetGamePlaytime'
import { createTestQueryClient } from '@/test/create-test-query-client'
import type { EntryCreate, EntryResponse, ExternalSearchResult } from '@/types'

vi.mock('@/services/entry.service')
vi.mock('@/hooks/useExternalSearch')
vi.mock('@/hooks/useGetGamePlaytime')
vi.mock('@/hooks/useDebounce', () => ({
  useDebounce: (value: string) => value,
}))
vi.mock('@/lib/env', () => ({
  env: {
    apiUrl: 'http://localhost:8000/api/v1',
    apiBaseUrl: 'http://localhost:8000',
  },
}))

const mockCreateEntry = vi.mocked(entryService.createEntry)
const mockUseExternalSearch = vi.mocked(useExternalSearch)
const mockUseGetGamePlaytime = vi.mocked(useGetGamePlaytime)

function makeResult(overrides: Partial<ExternalSearchResult> = {}): ExternalSearchResult {
  return {
    title: 'Frieren',
    year: 2023,
    cover_image: null,
    type: 'anime',
    source: 'AniList',
    progress_total: '28',
    slug: null,
    genres: [],
    season: 'fall',
    external_id: '154587',
    ...overrides,
  }
}

function searchReturns(result: ExternalSearchResult) {
  mockUseExternalSearch.mockReturnValue({
    results: [result],
    isLoading: false,
    isError: false,
    error: null,
  })
}

function renderPage() {
  return render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={['/entries/new']}>
        <Routes>
          <Route path="/entries/new" element={<CreateEntryPage />} />
          <Route path="/collection" element={<div data-testid="collection-page" />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>
  )
}

async function pickFromCatalog(query: string, title: string) {
  const user = userEvent.setup()
  await user.type(screen.getByPlaceholderText(/Buscar título/), query)
  await user.click(await screen.findByText(title))
  return user
}

async function submitted(): Promise<EntryCreate> {
  await waitFor(() => expect(mockCreateEntry).toHaveBeenCalled())
  return mockCreateEntry.mock.calls[0][0]
}

describe('CreateEntryPage', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    mockCreateEntry.mockResolvedValue({ id: 'entry-1' } as EntryResponse)
    mockUseGetGamePlaytime.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: false,
      error: null,
    })
  })

  it('elige entre películas homónimas y envía el id, año y portada de Trakt', async () => {
    const cover = '/api/v1/external/images/dune.webp'
    mockUseExternalSearch.mockReturnValue({
      results: [1984, 2021].map((year) =>
        makeResult({
          type: 'movie',
          title: 'Dune',
          source: 'Trakt',
          year,
          external_id: String(year),
          cover_image: cover,
        })
      ),
      isLoading: false,
      isError: false,
      error: null,
    })
    renderPage()
    const user = userEvent.setup()
    await user.selectOptions(screen.getByLabelText('Categoría de búsqueda'), 'movie')
    await user.type(screen.getByPlaceholderText(/Buscar título/), 'dune')
    expect(await screen.findByRole('button', { name: /Dune.*Película.*1984/ })).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: /Dune.*Película.*2021/ }))
    expect(screen.queryByText('Unidad de progreso')).toBeNull()
    expect(screen.queryByLabelText(/Total esperado/)).toBeNull()
    const status = document.getElementById('status') as HTMLSelectElement
    expect(Array.from(status.options, (option) => option.text)).toEqual([
      'Planeo ver',
      'Vista',
      'Abandonada',
    ])
    expect(status).toHaveValue('plan_to_watch')
    await user.selectOptions(status, 'completed')
    await user.click(screen.getByRole('button', { name: 'Crear entrada' }))
    expect(await submitted()).toMatchObject({
      type: 'movie',
      status: 'completed',
      year: 2021,
      external_source: 'trakt',
      external_id: '2021',
      cover_image: cover,
      progress_total: null,
      progress_unit: 'views',
    })
  })

  it('sets the season from an AniList anime and sends it with the external id', async () => {
    searchReturns(makeResult())
    renderPage()

    const user = await pickFromCatalog('frieren', 'Frieren')

    const season = screen.getByLabelText('Temporada')
    expect(season).toHaveValue('fall')
    expect(screen.getByRole('option', { name: 'Otoño' })).toHaveProperty('selected', true)
    expect(screen.getByRole('option', { name: 'Sin temporada' })).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Crear entrada' }))

    expect(await submitted()).toMatchObject({
      title: 'Frieren',
      type: 'anime',
      season: 'fall',
      external_source: 'anilist',
      external_id: '154587',
    })
  })

  it('hides the season for a manga and does not send it', async () => {
    searchReturns(
      makeResult({ type: 'manga', title: 'Berserk', season: null, external_id: '30002' })
    )
    renderPage()

    const user = await pickFromCatalog('berserk', 'Berserk')

    expect(screen.queryByLabelText('Temporada')).not.toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Crear entrada' }))

    const data = await submitted()
    expect(data.season ?? null).toBeNull()
    expect(data).toMatchObject({ external_source: 'anilist', external_id: '30002' })
  })

  it('hides the season for a game and sends the IGDB id', async () => {
    searchReturns(
      makeResult({
        type: 'game',
        title: 'Hades',
        source: 'IGDB',
        season: null,
        external_id: '113112',
        progress_total: null,
      })
    )
    renderPage()

    const user = await pickFromCatalog('hades', 'Hades')

    expect(screen.queryByLabelText('Temporada')).not.toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Crear entrada' }))

    const data = await submitted()
    expect(data.season ?? null).toBeNull()
    expect(data).toMatchObject({ external_source: 'igdb', external_id: '113112' })
  })

  it('stops sending the external id after the title is edited by hand', async () => {
    searchReturns(makeResult())
    renderPage()

    const user = await pickFromCatalog('frieren', 'Frieren')
    await user.click(screen.getByRole('button', { name: 'Desvincular y editar' }))
    const title = screen.getByLabelText('Título')
    await user.clear(title)
    await user.type(title, 'Frieren temporada 2')
    await user.click(screen.getByRole('button', { name: 'Crear entrada' }))

    const data = await submitted()
    expect(data.title).toBe('Frieren temporada 2')
    expect(data.external_source ?? null).toBeNull()
    expect(data.external_id ?? null).toBeNull()
  })

  it('stops sending the external id and the season after the type is changed', async () => {
    searchReturns(makeResult())
    renderPage()

    const user = await pickFromCatalog('frieren', 'Frieren')
    await user.click(screen.getByRole('button', { name: 'Desvincular y editar' }))
    // El select de tipo usa su propio id y su etiqueta no queda asociada.
    await user.selectOptions(document.getElementById('type')!, 'manga')

    expect(screen.queryByLabelText('Temporada')).not.toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Crear entrada' }))

    const data = await submitted()
    expect(data.type).toBe('manga')
    expect(data.season ?? null).toBeNull()
    expect(data.external_source ?? null).toBeNull()
    expect(data.external_id ?? null).toBeNull()
  })

  it('lets the user pick a season by hand for an anime', async () => {
    mockUseExternalSearch.mockReturnValue({
      results: [],
      isLoading: false,
      isError: false,
      error: null,
    })
    renderPage()
    const user = userEvent.setup()

    await user.type(screen.getByLabelText('Título'), 'Monster')
    await user.selectOptions(screen.getByLabelText('Temporada'), 'spring')
    await user.click(screen.getByRole('button', { name: 'Crear entrada' }))

    const data = await submitted()
    expect(data).toMatchObject({ title: 'Monster', type: 'anime', season: 'spring' })
    expect(data.external_source ?? null).toBeNull()
  })
})
