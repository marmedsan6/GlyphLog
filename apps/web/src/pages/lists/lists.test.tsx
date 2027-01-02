import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { Toaster } from '@/components/ui/toaster'
import * as listService from '@/services/list.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import type { EntryListItem } from '@/types'
import { CreateListPage } from './create-list.page'
import { EditListPage } from './edit-list.page'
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
  updateList: vi.fn(),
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
          <Route path="/lists/:id/edit" element={<EditListPage />} />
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
    expect(screen.queryByRole('link', { name: 'Editar lista' })).toBeNull()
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

  it('pide confirmación con el nombre antes de borrar, y avisa de que las obras siguen', async () => {
    serveList(manual, [frieren])
    api.deleteList.mockRejectedValueOnce(new Error('Sin conexión')).mockResolvedValue()
    open('/lists/m')
    fireEvent.click(await screen.findByRole('button', { name: 'Borrar lista' }))
    const dialog = await screen.findByRole('alertdialog', { name: '¿Borrar lista?' })
    expect(dialog).toHaveTextContent(
      'Se borrará Para el fin de semana. Las obras siguen en tu colección.'
    )
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }))
    await waitFor(() => expect(screen.queryByRole('alertdialog')).toBeNull())
    expect(api.deleteList).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole('button', { name: 'Borrar lista' }))
    const confirm = async () =>
      within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Borrar lista' })
    fireEvent.click(await confirm())
    // Si falla, el diálogo sigue abierto y lo dice.
    expect(await screen.findByRole('alert')).toHaveTextContent('Sin conexión')
    fireEvent.click(await confirm())
    expect(await screen.findByText('Lista borrada')).toBeInTheDocument()
    expect(await screen.findByRole('heading', { name: 'Mis listas' })).toBeInTheDocument()
    expect(api.deleteList).toHaveBeenCalledTimes(2)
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

describe('Editar lista', () => {
  it('cambia el nombre y los filtros de una que se llena sola, y la enseña ya cambiada', async () => {
    // «Teatro» ya no está en ninguna obra: el filtro guardado se tiene que seguir viendo.
    const saved = { ...auto, filters: { type: 'anime', genre: 'Teatro', min_rating: 9 } as const }
    serveList(saved, [frieren])
    open('/lists/x')
    fireEvent.click(await screen.findByRole('link', { name: 'Editar lista' }))

    expect(await screen.findByLabelText('Nombre')).toHaveValue('Mis nueves')
    expect(screen.queryByText('¿Cómo se llena?')).toBeNull()
    expect(screen.getByLabelText('Tipo')).toHaveValue('anime')
    expect(screen.getByLabelText('Género')).toHaveValue('Teatro')
    expect(screen.getByLabelText('Nota mínima')).toHaveValue('9')

    const edited = { ...saved, name: 'Mis ochos', filters: { ...saved.filters, min_rating: 8 } }
    api.updateList.mockImplementation(async () => {
      serveList(edited, [frieren])
      return edited
    })
    fireEvent.change(screen.getByLabelText('Nombre'), { target: { value: 'Mis ochos' } })
    fireEvent.change(screen.getByLabelText('Nota mínima'), { target: { value: '8' } })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))

    expect(await screen.findByRole('heading', { name: 'Mis ochos' })).toBeInTheDocument()
    expect(
      screen.getByText('1 obra. Se rellena sola: anime, teatro, nota de 8 o más')
    ).toBeInTheDocument()
    expect(api.updateList).toHaveBeenCalledWith('x', {
      name: 'Mis ochos',
      filters: { type: 'anime', genre: 'Teatro', min_rating: 8 },
    })
  })

  it('de una que llena la persona solo cambia el nombre, y no lo pierde si falla', async () => {
    serveList(manual, [frieren])
    api.updateList.mockRejectedValue(new Error('Sin conexión'))
    open('/lists/m/edit')
    const name = await screen.findByLabelText('Nombre')
    expect(screen.queryByLabelText('Tipo')).toBeNull()

    fireEvent.change(name, { target: { value: '  ' } })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    expect(await screen.findAllByText('Ponle un nombre')).not.toHaveLength(0)
    expect(api.updateList).not.toHaveBeenCalled()

    fireEvent.change(name, { target: { value: 'Verano' } })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar cambios' }))
    expect(await screen.findByText('No se ha podido guardar la lista')).toBeInTheDocument()
    expect(api.updateList).toHaveBeenCalledWith('m', { name: 'Verano' })
    expect(screen.getByLabelText('Nombre')).toHaveValue('Verano')
  })

  it('Favoritas no se edita', async () => {
    serveList(favorites, [frieren])
    open('/lists/favorites/edit')
    expect(await screen.findByRole('heading', { name: 'Favoritas' })).toBeInTheDocument()
    expect(screen.queryByLabelText('Nombre')).toBeNull()
  })
})
