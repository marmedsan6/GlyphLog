import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { Toaster } from '@/components/ui/toaster'
import * as listService from '@/services/list.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import type { EntryListItem } from '@/types'
import { CreateListPage } from './create-list.page'
import { ListPage } from './list.page'
import { ListsPage } from './lists.page'

vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: 'http://localhost:8000' },
}))
vi.mock('@/services/list.service', async (original) => ({
  ...(await original<typeof listService>()),
  getLists: vi.fn(),
  getList: vi.fn(),
  createList: vi.fn(),
  deleteList: vi.fn(),
  previewList: vi.fn(),
  getListGenres: vi.fn(),
  setListMember: vi.fn(),
}))

const api = vi.mocked(listService)

const favorites: listService.ListSummary = {
  id: 'favorites',
  name: 'Favoritas',
  kind: 'favorites',
  filters: null,
  total: 1,
  covers: [null],
}
const manual: listService.ListSummary = {
  ...favorites,
  id: 'm',
  name: 'Para el fin de semana',
  kind: 'manual',
}
const auto: listService.ListSummary = {
  ...favorites,
  id: 'x',
  name: 'Mis nueves',
  kind: 'auto',
  filters: { min_rating: 9 },
  total: 2,
}
const frieren = {
  id: 'a',
  title: 'Frieren',
  type: 'anime',
  status: 'completed',
  rating: 9,
  year: 2023,
  cover_image: null,
  is_favorite: true,
  release_status: null,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
} as EntryListItem

function serveList(list: listService.ListSummary, entries: EntryListItem[]): void {
  api.getList.mockResolvedValue({
    list: { ...list, total: entries.length },
    entries: entries as listService.ListPage['entries'],
    page: 1,
    limit: 60,
    total_pages: 1,
  })
}

function open(path: string): void {
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route path="/lists" element={<ListsPage />} />
          <Route path="/lists/new" element={<CreateListPage />} />
          <Route path="/lists/:id" element={<ListPage />} />
        </Routes>
        <Toaster />
      </MemoryRouter>
    </QueryClientProvider>
  )
}

beforeEach(() => {
  vi.clearAllMocks()
  api.getLists.mockResolvedValue([favorites, manual, auto])
  api.getListGenres.mockResolvedValue(['Drama', 'Action'])
  api.previewList.mockResolvedValue({ total: 1, covers: [null] })
})

describe('Mis listas', () => {
  it('enseña Favoritas primero y distingue las que se llenan solas', async () => {
    open('/lists')
    await screen.findByRole('link', { name: /^Favoritas/ })
    const links = screen.getAllByRole('link').slice(1) // El primero es «Nueva lista».
    expect(links.map((link) => link.getAttribute('href'))).toEqual([
      '/lists/favorites',
      '/lists/m',
      '/lists/x',
    ])
    expect(links[1]).toHaveAccessibleName('Para el fin de semana 1 obra')
    expect(links[2]).toHaveAccessibleName('Mis nueves 2 obras, se rellena sola')
  })

  it('no deja borrar Favoritas ni quitar obras de una lista que se llena sola', async () => {
    serveList(favorites, [frieren])
    open('/lists/favorites')
    expect(await screen.findByRole('link', { name: /Frieren/ })).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Borrar lista' })).toBeNull()
    expect(screen.queryByRole('button', { name: /^Quitar de la lista/ })).toBeNull()
  })

  it('describe los filtros y explica por qué está vacía', async () => {
    serveList(auto, [])
    open('/lists/x')
    expect(await screen.findByText('0 obras. Se rellena sola: nota de 9 o más')).toBeInTheDocument()
    expect(screen.getByText('No hay entradas con estos filtros.')).toBeInTheDocument()
  })

  it('quita una obra de una lista propia', async () => {
    serveList(manual, [frieren])
    api.setListMember.mockImplementation(async () => serveList(manual, []))
    open('/lists/m')
    fireEvent.click(await screen.findByRole('button', { name: 'Quitar de la lista: Frieren' }))
    await waitFor(() => expect(api.setListMember).toHaveBeenCalledWith('m', 'a', false))
    expect(await screen.findByText('Abre una ficha y pulsa «Añadir a lista».')).toBeInTheDocument()
  })

  it('borra la lista y avisa de que las obras siguen', async () => {
    serveList(manual, [frieren])
    api.deleteList.mockResolvedValue()
    open('/lists/m')
    fireEvent.click(await screen.findByRole('button', { name: 'Borrar lista' }))
    expect(await screen.findByText('Las obras siguen en tu colección.')).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: 'Mis listas' })).toBeInTheDocument()
  })
})

describe('Nueva lista', () => {
  it('cuenta lo que entra con cada filtro y crea la lista con ellos', async () => {
    api.createList.mockResolvedValue(auto)
    serveList(auto, [frieren])
    open('/lists/new')
    expect(await screen.findByText('Ahora mismo entra 1 obra')).toBeInTheDocument()

    fireEvent.change(screen.getByLabelText('Estado'), { target: { value: 'watching' } })
    await screen.findByRole('option', { name: 'Acción' })
    fireEvent.change(screen.getByLabelText('Género'), { target: { value: 'Action' } })
    fireEvent.change(screen.getByLabelText('Nota mínima'), { target: { value: '9' } })
    // Una película no está «en curso»: el estado se suelta.
    fireEvent.change(screen.getByLabelText('Tipo'), { target: { value: 'movie' } })
    expect(screen.getByLabelText('Estado')).toHaveValue('')
    const filters = { type: 'movie', status: null, genre: 'Action', min_rating: 9 }
    await waitFor(() => expect(api.previewList).toHaveBeenLastCalledWith(filters))

    fireEvent.click(screen.getByRole('button', { name: 'Crear lista' }))
    expect(await screen.findByText('Ponle un nombre')).toBeInTheDocument()
    expect(api.createList).not.toHaveBeenCalled()

    fireEvent.change(screen.getByLabelText('Nombre'), { target: { value: 'Mis nueves' } })
    fireEvent.click(screen.getByRole('button', { name: 'Crear lista' }))
    expect(await screen.findByRole('heading', { name: 'Mis nueves' })).toBeInTheDocument()
    expect(api.createList.mock.calls[0][0]).toEqual({ name: 'Mis nueves', kind: 'auto', filters })
  })

  it('una lista que llena la persona no lleva filtros', async () => {
    api.createList.mockResolvedValue(manual)
    serveList(manual, [])
    open('/lists/new')
    fireEvent.click(screen.getByRole('button', { name: /^La lleno yo/ }))
    expect(screen.queryByLabelText('Tipo')).toBeNull()
    fireEvent.change(screen.getByLabelText('Nombre'), { target: { value: 'Con Laura' } })
    fireEvent.click(screen.getByRole('button', { name: 'Crear lista' }))
    await screen.findByRole('heading', { name: 'Para el fin de semana' })
    expect(api.createList.mock.calls[0][0]).toEqual({ name: 'Con Laura', kind: 'manual' })
  })
})
