import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom'
import { QueryClientProvider } from '@tanstack/react-query'
import * as entryService from '@/services/entry.service'
import * as searchService from '@/services/external-search.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { attribution, emptyDetails, overview, relatedItem } from '@/test/entry-details'
import type { EntryDetails, EntryResponse } from '@/types'
import { EntryDetailPage } from './entry-detail.page'

vi.mock('@/services/entry.service')
vi.mock('@/services/external-search.service')
// Los comentarios tienen sus propios tests: aquí no llegan a cargarse.
vi.mock('@/services/community.service', () => ({ getComments: () => new Promise(() => {}) }))
vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: 'http://localhost:8000' },
}))

const api = vi.mocked(entryService)

function makeEntry(overrides: Partial<EntryResponse> = {}): EntryResponse {
  return {
    id: 'entry-1',
    user_id: 'user-1',
    title: 'Frieren',
    type: 'anime',
    status: 'watching',
    rating: 9.5,
    year: 2023,
    notes: null,
    cover_image: null,
    genres: null,
    season: null,
    seasons: null,
    external_source: 'anilist',
    external_id: '154587',
    progress_unit: 'episodes',
    progress_total: 28,
    current_progress: 17,
    release_status: 'ongoing',
    has_history: false,
    is_favorite: false,
    created_at: '2024-01-01T00:00:00Z',
    updated_at: '2024-01-02T00:00:00Z',
    ...overrides,
  }
}

function Location() {
  const { search, hash } = useLocation()
  return <output data-testid="location">{search + hash}</output>
}

async function open(
  details: EntryDetails | Error,
  { url = '', entry = {} }: { url?: string; entry?: Partial<EntryResponse> } = {}
) {
  api.getEntry.mockResolvedValue(makeEntry(entry))
  if (details instanceof Error) api.getEntryDetails.mockRejectedValue(details)
  else api.getEntryDetails.mockResolvedValue(details)
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={[`/entries/entry-1${url}`]}>
        <Routes>
          <Route path="/entries/:id" element={<EntryDetailPage />} />
        </Routes>
        <Location />
      </MemoryRouter>
    </QueryClientProvider>
  )
  await screen.findByRole('heading', { level: 1 })
  await waitFor(() => expect(screen.queryByText(/Cargando la información/)).toBeNull())
}

const tabNames = () => screen.getAllByRole('tab').map((tab) => tab.textContent)

const airing = emptyDetails({
  overview: overview(),
  episodes: {
    attribution: attribution(),
    total: 28,
    aired: 20,
    next_number: 21,
    seasons: [],
    new_season: null,
    next_airs_at: new Date(Date.now() + 49 * 3_600_000).toISOString(),
  },
})

describe('ficha completa', () => {
  beforeEach(() => vi.clearAllMocks())
  afterEach(() => vi.unstubAllGlobals())

  it('shows each rating in its own scale next to mine, and the synopsis marked as English', async () => {
    await open(
      emptyDetails({
        overview: overview(),
        ratings: [
          { attribution: attribution(), provider: 'anilist', value: 90, scale: 100, votes: null },
          {
            attribution: attribution('simkl'),
            provider: 'my_anime_list',
            value: 9.3,
            scale: 10,
            votes: 700000,
          },
        ],
        pages: [{ name: 'IMDb', url: 'https://www.imdb.com/title/tt1/' }],
      })
    )

    expect(screen.getByText('9,5 / 10').parentElement).toHaveTextContent('Tu nota')
    expect(screen.getByRole('link', { name: /90 \/ 100/ })).toHaveTextContent('AniList')
    const mal = screen.getByRole('link', { name: /9,3 \/ 10/ })
    expect(mal).toHaveTextContent('MyAnimeList, vía Simkl')
    expect(mal).toHaveAttribute('href', 'https://example.invalid/simkl')
    expect(screen.getByRole('link', { name: /Ver en IMDb/ })).toBeInTheDocument()
    expect(screen.getByText('An elf mage.').closest('[lang="en"]')).not.toBeNull()
    expect(screen.getByRole('link', { name: 'AniList' })).toHaveAttribute(
      'href',
      'https://example.invalid/anilist'
    )
  })

  it('keeps the open tab in the address and moves with the keyboard', async () => {
    await open(airing, { url: '?tab=datos' })

    expect(tabNames()).toEqual(['Resumen', 'Episodios', 'Datos', 'Comentarios'])
    const data = screen.getByRole('tab', { name: 'Datos' })
    expect(data).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByText('MADHOUSE')).toBeInTheDocument()

    fireEvent.keyDown(data, { key: 'ArrowLeft' })
    expect(screen.getByTestId('location')).toHaveTextContent('?tab=episodios')
    expect(screen.getByRole('tab', { name: 'Episodios' })).toHaveFocus()
    fireEvent.keyDown(document.activeElement!, { key: 'Home' })
    expect(screen.getByTestId('location')).toBeEmptyDOMElement()
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowLeft' })
    expect(screen.getByRole('tab', { name: 'Comentarios' })).toHaveFocus()
  })

  it('usa las temporadas recientes, bloquea los no emitidos y suma los episodios anteriores', async () => {
    const seasons = [
      { number: 1, episodes: 10, aired: 10 },
      { number: 2, episodes: 3, aired: 2 },
    ]
    const entry = {
      type: 'series',
      external_source: 'trakt',
      current_progress: 10,
      seasons: seasons.slice(0, 1),
    } as const
    api.updateEntry.mockResolvedValue(makeEntry({ ...entry, current_progress: 12 }))
    await open(
      emptyDetails({
        episodes: {
          attribution: attribution('trakt'),
          seasons,
          total: 13,
          aired: 12,
          new_season: null,
          next_number: 13,
          next_airs_at: null,
        },
      }),
      { entry, url: '?tab=episodios' }
    )
    const season = (await screen.findByText('Temporada 2')).closest('details')!
    expect(season).toHaveAttribute('open')
    expect(within(season).getByRole('button', { name: 'Episodio 3, sin emitir' })).toBeDisabled()
    fireEvent.click(within(season).getByRole('button', { name: 'Episodio 2' }))
    await waitFor(() => expect(api.updateEntry).toHaveBeenCalled())
    expect(api.updateEntry.mock.calls[0][1]).toMatchObject({ current_progress: 12 })
  })

  it('marca y desmarca una película sin contador', async () => {
    const entry = {
      type: 'movie',
      status: 'plan_to_watch',
      progress_unit: 'views',
      progress_total: 1,
      current_progress: 0,
    } as const
    api.updateEntry
      .mockResolvedValueOnce(makeEntry({ ...entry, status: 'completed', current_progress: 1 }))
      .mockResolvedValueOnce(makeEntry(entry))
    await open(emptyDetails(), { entry })
    expect(screen.queryByRole('progressbar')).toBeNull()
    expect(tabNames()).not.toContain('Episodios')
    fireEvent.click(screen.getByRole('button', { name: 'Marcar como vista' }))
    await waitFor(() => expect(api.updateEntry).toHaveBeenCalledTimes(1))
    fireEvent.click(await screen.findByRole('button', { name: 'Marcar como no vista' }))
    await waitFor(() => expect(api.updateEntry).toHaveBeenCalledTimes(2))
    expect(api.updateEntry.mock.calls.map((call) => call[1].status)).toEqual([
      'completed',
      'plan_to_watch',
    ])
  })

  it('marks up to the pressed episode, unmarks the last one and locks what has not aired', async () => {
    api.updateEntry.mockImplementation(async (_id, body) => makeEntry(body as EntryResponse))
    await open(airing, { url: '?tab=episodios' })

    expect(screen.getByText(/El episodio 21 sale dentro de 2 días/)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Episodio 21, sin emitir' })).toBeDisabled()

    fireEvent.click(screen.getByRole('button', { name: 'Episodio 20' }))
    await waitFor(() => expect(api.updateEntry).toHaveBeenCalled())
    expect(api.updateEntry.mock.calls[0][1]).toMatchObject({ current_progress: 20 })

    fireEvent.click(await screen.findByRole('button', { name: 'Episodio 20, visto' }))
    await waitFor(() => expect(api.updateEntry).toHaveBeenCalledTimes(2))
    expect(api.updateEntry.mock.calls[1][1]).toMatchObject({ current_progress: 19 })
  })

  it('opens only the current range of a long series', async () => {
    await open(emptyDetails({ overview: overview({ total: null }) }), {
      url: '?tab=episodios',
      entry: { progress_total: 250, current_progress: 130 },
    })

    const isOpen = (text: string) => screen.getByText(text).closest('details')!.open
    expect(isOpen('Del 1 al 100')).toBe(false)
    expect(isOpen('Del 101 al 200')).toBe(true)
    expect(isOpen('Del 201 al 250')).toBe(false)
    expect(screen.getByText('30 de 100 vistos')).toBeInTheDocument()
  })

  it.each([
    ['una fuente caída', emptyDetails({ unavailable: ['anilist'] }), /AniList no responde/],
    ['la petición falla', new Error('500'), /No se ha podido cargar/],
  ])('lets me track with %s', async (_name, details, notice) => {
    api.updateEntry.mockResolvedValue(makeEntry({ current_progress: 18 }))
    await open(details)

    expect(await screen.findByText(notice)).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Vincular con el catálogo' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Visto el 18' }))
    await waitFor(() => expect(api.updateEntry).toHaveBeenCalled())
  })

  it('links with the catalog only after choosing a result', async () => {
    vi.mocked(searchService.searchExternal).mockResolvedValue({
      results: [
        {
          title: 'Sousou no Frieren',
          type: 'anime',
          year: 2023,
          source: 'AniList',
          external_id: '154587',
        } as never,
      ],
    } as never)
    api.linkEntry.mockResolvedValue(makeEntry())
    await open(emptyDetails(), { entry: { external_source: null, external_id: null } })

    fireEvent.click(await screen.findByRole('button', { name: 'Vincular con el catálogo' }))
    const dialog = await screen.findByRole('dialog')
    const confirm = within(dialog).getByRole('button', { name: 'Vincular con esta obra' })
    fireEvent.click(await within(dialog).findByRole('button', { name: /Sousou no Frieren/ }))
    expect(api.linkEntry).not.toHaveBeenCalled()
    fireEvent.click(confirm)

    await waitFor(() => expect(api.linkEntry).toHaveBeenCalledWith('entry-1', '154587'))
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  })

  it('marks the related works I have and adds the rest', async () => {
    api.createEntry.mockResolvedValue(makeEntry({ id: 'new', status: 'plan_to_watch' }))
    await open(
      emptyDetails({
        overview: overview(),
        related: {
          attribution: attribution(),
          items: [
            relatedItem(),
            relatedItem({
              relation: 'source',
              type: 'manga',
              title: 'Frieren (manga)',
              external_id: '118586',
              entry_id: 'mine',
              entry_status: 'watching',
            }),
          ],
        },
      }),
      { url: '?tab=relacionado' }
    )

    const mine = screen.getByRole('link', { name: 'Abrir tu ficha de Frieren (manga)' })
    expect(mine).toHaveAttribute('href', '/entries/mine')
    expect(mine).toHaveTextContent('En tu biblioteca: Leyendo')
    fireEvent.click(screen.getByRole('button', { name: 'Añadir Frieren 2' }))
    expect(
      await screen.findByRole('link', { name: 'Abrir tu ficha de Frieren 2' })
    ).toHaveAttribute('href', '/entries/new')
    expect(api.createEntry.mock.calls[0][0]).toMatchObject({
      status: 'plan_to_watch',
      season: 'winter',
      progress_total: 10,
      external_source: 'anilist',
      external_id: '182255',
    })
  })

  it('offers the longer total of the catalog without changing it alone', async () => {
    api.correctEntry.mockResolvedValue(makeEntry({ progress_total: 28 }))
    await open(airing, { entry: { progress_total: 24 } })

    expect(api.correctEntry).not.toHaveBeenCalled()
    fireEvent.click(await screen.findByRole('button', { name: 'Usar 28 como total' }))
    await waitFor(() =>
      expect(api.correctEntry).toHaveBeenCalledWith('entry-1', { progress_total: 28 })
    )
  })

  it('tells how many hours are left in a game', async () => {
    await open(
      emptyDetails({
        overview: overview({ total: null }),
        playtime: {
          attribution: attribution('igdb'),
          hours: { story: 38.7, extras: 68.6, complete: null },
        },
      }),
      {
        url: '?tab=duracion',
        entry: { type: 'game', progress_unit: 'hours', progress_total: 40, current_progress: 40 },
      }
    )

    expect(screen.getByText('Ya has jugado las 38,7 h')).toBeInTheDocument()
    expect(screen.getByText('Te quedan 28,6 h de 68,6 h')).toBeInTheDocument()
    expect(screen.queryByText('Completista')).toBeNull()
  })

  it('puts the tracking in its own tab on a phone, with the next episode above', async () => {
    vi.stubGlobal('matchMedia', () => ({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }))
    await open(airing, { url: '#nota' })

    expect(tabNames()).toEqual(['Resumen', 'Seguimiento', 'Episodios', 'Datos', 'Comentarios'])
    expect(screen.getByRole('tab', { name: 'Seguimiento' })).toHaveAttribute(
      'aria-selected',
      'true'
    )
    expect(screen.getAllByRole('button', { name: 'Visto el 18' })).toHaveLength(1)

    fireEvent.click(screen.getByRole('tab', { name: 'Resumen' }))
    expect(screen.queryByLabelText('Tu nota')).toBeNull()
    expect(screen.getByRole('button', { name: 'Visto el 18' })).toBeInTheDocument()
  })
})
