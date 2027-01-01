import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { ChatCandidates, ChatListing } from './chat-listing'
import { getListing, type ListingItem, type ListingQuery } from '@/services/ai.service'
import { createEntry } from '@/services/entry.service'
import type { EntryResponse } from '@/types'
import { TestQueryProvider } from '@/test/query-client-provider'

vi.mock('@/services/ai.service', () => ({ getListing: vi.fn() }))
vi.mock('@/services/entry.service', () => ({ createEntry: vi.fn() }))

const mockGetListing = vi.mocked(getListing)
const mockCreateEntry = vi.mocked(createEntry)

const query: ListingQuery = {
  source: 'catalog',
  type: 'anime',
  year: 2025,
  season: 'winter',
  month: null,
  genre: null,
}

function makeItem(id: number, overrides: Partial<ListingItem> = {}): ListingItem {
  return {
    type: 'anime',
    title: `Obra ${id}`,
    year: 2025,
    cover_url: 'https://example.com/cover.jpg',
    genres: [],
    score: 8.2,
    rating: null,
    external_source: 'anilist',
    external_id: String(id),
    season: 'winter',
    progress_total: 12,
    release_status: 'finished',
    entry_id: null,
    ...overrides,
  }
}

function renderListing(listing = query) {
  return render(
    <TestQueryProvider>
      <ChatListing query={listing} />
    </TestQueryProvider>
  )
}

describe('ChatListing', () => {
  beforeEach(() => {
    mockGetListing.mockReset()
    mockCreateEntry.mockReset()
  })

  it('enseña las tarjetas y enlaza a la ficha de las que ya están en la colección', async () => {
    mockGetListing.mockResolvedValue({
      items: [makeItem(1, { entry_id: 'e1' }), makeItem(2)],
      page: 1,
      has_more: false,
    })
    renderListing()

    const list = await screen.findByRole('list')
    expect(screen.getByRole('region', { name: 'Anime de invierno de 2025' })).toBeInTheDocument()
    expect(within(list).getAllByRole('listitem')).toHaveLength(2)
    expect(screen.getByRole('link', { name: /Obra 1/ })).toHaveAttribute('href', '/entries/e1')
    expect(screen.getByRole('button', { name: 'Añadir Obra 2' })).toBeEnabled()
    expect(screen.queryByRole('button', { name: 'Ver más' })).not.toBeInTheDocument()
  })

  it('pide la página siguiente con «Ver más» y no repite obras', async () => {
    mockGetListing
      .mockResolvedValueOnce({ items: [makeItem(1), makeItem(2)], page: 1, has_more: true })
      .mockResolvedValueOnce({ items: [makeItem(2), makeItem(3)], page: 2, has_more: false })
    renderListing()

    await userEvent.click(await screen.findByRole('button', { name: 'Ver más' }))

    expect(await screen.findByText('Obra 3')).toBeInTheDocument()
    expect(mockGetListing).toHaveBeenLastCalledWith(query, 2)
    expect(screen.getAllByRole('listitem')).toHaveLength(3)
  })

  it('añade la obra con su identificador del catálogo y pasa a enlazar su ficha', async () => {
    mockGetListing.mockResolvedValue({ items: [makeItem(7)], page: 1, has_more: false })
    mockCreateEntry.mockResolvedValue({ id: 'nueva' } as EntryResponse)
    renderListing()

    await userEvent.click(await screen.findByRole('button', { name: 'Añadir Obra 7' }))

    expect(await screen.findByRole('link', { name: /Obra 7/ })).toHaveAttribute(
      'href',
      '/entries/nueva'
    )
    expect(mockCreateEntry.mock.calls[0][0]).toMatchObject({
      title: 'Obra 7',
      status: 'plan_to_watch',
      season: 'winter',
      external_source: 'anilist',
      external_id: '7',
    })
  })

  it('deja reintentar si el catálogo no responde', async () => {
    mockGetListing
      .mockRejectedValueOnce(new Error('caído'))
      .mockResolvedValueOnce({ items: [makeItem(1)], page: 1, has_more: false })
    renderListing()

    expect(await screen.findByRole('alert')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Reintentar' }))

    expect(await screen.findByText('Obra 1')).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('dice que no hay nada si el listado llega vacío', async () => {
    mockGetListing.mockResolvedValue({ items: [], page: 1, has_more: false })
    renderListing()

    expect(await screen.findByText(/No hay nada con esos filtros/)).toBeInTheDocument()
  })

  it('en la colección enseña tu nota y enlaza la ficha, aunque la obra se escribiera a mano', async () => {
    const mine = { external_source: null, external_id: null, score: null, entry_id: 'e1' }
    mockGetListing.mockResolvedValue({
      items: [makeItem(1, { ...mine, rating: 9 }), makeItem(2, { ...mine, entry_id: 'e2' })],
      page: 1,
      has_more: false,
    })
    renderListing({ ...query, source: 'collection', status: 'completed' })

    expect(await screen.findByText('Tu nota: 9,0')).toBeInTheDocument()
    expect(screen.getAllByRole('listitem')).toHaveLength(2)
    expect(screen.getByRole('link', { name: 'Ver ficha: abrir tu ficha de Obra 2' })).toBeVisible()
  })

  it('los candidatos enseñan el año y se pueden añadir', () => {
    render(
      <TestQueryProvider>
        <ChatCandidates items={[makeItem(1, { year: 2023 }), makeItem(2, { entry_id: 'e2' })]} />
      </TestQueryProvider>
    )
    const list = screen.getByRole('list', { name: 'Obras que encajan' })
    expect(within(list).getByText('2023')).toBeInTheDocument()
    expect(within(list).getByRole('button', { name: 'Añadir Obra 1' })).toBeEnabled()
    expect(within(list).getByRole('link', { name: /Obra 2/ })).toHaveAttribute('href', '/entries/e2')
  })
})
