import { beforeEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { QueryClientProvider, useQuery } from '@tanstack/react-query'
import { Toaster } from '@/components/ui/toaster'
import * as listService from '@/services/list.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import type { EntryResponse } from '@/types'
import { FavoriteButton } from './favorite-button'

vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: 'http://localhost:8000' },
}))
vi.mock('@/services/list.service', async (original) => ({
  ...(await original<typeof listService>()),
  setListMember: vi.fn(),
}))

const setListMember = vi.mocked(listService.setListMember)

// Como la ficha: el corazón sale de la entrada que hay en la caché.
function Heart() {
  const { data } = useQuery<EntryResponse>({
    queryKey: ['entry', 'a'],
    queryFn: () => Promise.reject(new Error('no se vuelve a pedir')),
    staleTime: Infinity,
  })
  return data ? <FavoriteButton entry={data} variant="cover" /> : null
}

function renderHeart(isFavorite: boolean) {
  const client = createTestQueryClient()
  client.setQueryData(['entry', 'a'], { id: 'a', title: 'Frieren', is_favorite: isFavorite })
  render(
    <QueryClientProvider client={client}>
      <Heart />
      <Toaster />
    </QueryClientProvider>
  )
  return client
}

const heart = () => screen.getByRole('button', { name: /favoritas: Frieren$/ })

// Cada petición espera a que la prueba la resuelva.
function holdRequests() {
  const requests: { resolve: () => void; reject: (error: Error) => void }[] = []
  setListMember.mockImplementation(
    () => new Promise<void>((resolve, reject) => requests.push({ resolve, reject }))
  )
  return requests
}

describe('FavoriteButton', () => {
  beforeEach(() => vi.clearAllMocks())

  it('responde antes que el servidor y guarda el cambio', async () => {
    const requests = holdRequests()
    const client = renderHeart(false)
    expect(heart()).toHaveAttribute('aria-pressed', 'false')

    fireEvent.click(heart())
    await waitFor(() => expect(heart()).toHaveAttribute('aria-pressed', 'true'))
    expect(heart()).toHaveAccessibleName('Quitar de favoritas: Frieren')
    expect(setListMember).toHaveBeenCalledWith('favorites', 'a', true)
    expect(client.getQueryData<EntryResponse>(['entry', 'a'])?.is_favorite).toBe(false)

    await act(async () => requests[0].resolve())
    expect(await screen.findByText('En favoritas')).toBeInTheDocument()
    expect(client.getQueryData<EntryResponse>(['entry', 'a'])?.is_favorite).toBe(true)
    expect(heart()).toHaveAttribute('aria-pressed', 'true')
  })

  it('vuelve atrás y lo dice si falla la petición', async () => {
    const requests = holdRequests()
    renderHeart(true)

    fireEvent.click(heart())
    await waitFor(() => expect(heart()).toHaveAttribute('aria-pressed', 'false'))
    await act(async () => requests[0].reject(new Error('Sin conexión')))

    expect(await screen.findByText('No se ha podido quitar de favoritas')).toBeInTheDocument()
    await waitFor(() => expect(heart()).toHaveAttribute('aria-pressed', 'true'))
  })

  it('manda los toques seguidos en orden, de uno en uno', async () => {
    const requests = holdRequests()
    renderHeart(false)

    fireEvent.click(heart())
    await waitFor(() => expect(heart()).toHaveAttribute('aria-pressed', 'true'))
    fireEvent.click(heart())
    await waitFor(() => expect(heart()).toHaveAttribute('aria-pressed', 'false'))
    expect(setListMember).toHaveBeenCalledTimes(1)

    await act(async () => requests[0].resolve())
    await waitFor(() => expect(setListMember).toHaveBeenCalledTimes(2))
    expect(setListMember).toHaveBeenLastCalledWith('favorites', 'a', false)
    expect(heart()).toHaveAttribute('aria-pressed', 'false')
    await act(async () => requests[1].resolve())
    await waitFor(() => expect(heart()).toHaveAttribute('aria-pressed', 'false'))
  })
})
