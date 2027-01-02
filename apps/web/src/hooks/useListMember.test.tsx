import { act, renderHook, waitFor } from '@testing-library/react'
import { QueryClientProvider, type QueryClient } from '@tanstack/react-query'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { clearAccessToken, setAccessToken } from '@/lib/auth-token'
import { keepOfflineLibrary } from '@/lib/offline-library'
import * as entryService from '@/services/entry.service'
import * as listService from '@/services/list.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import type { EntryResponse } from '@/types'
import { useEntrySaver } from './useEntrySaver'
import { useListMember } from './useListMember'

vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: 'http://localhost:8000' },
}))
vi.mock('@/lib/idb-store', () => ({ idbGet: vi.fn(), idbSet: vi.fn(), idbDelete: vi.fn() }))
vi.mock('@/services/entry.service')
vi.mock('@/services/list.service', async (original) => ({
  ...(await original<typeof listService>()),
  setListMember: vi.fn(),
}))

const entry = {
  id: 'a',
  title: 'Frieren',
  type: 'anime',
  status: 'watching',
  current_progress: 2,
  rating: null,
  is_favorite: false,
  updated_at: '2026-01-01T00:00:00Z',
} as EntryResponse
const LIST_KEY = ['entries', { status: 'watching' }]

function renderHeart(client: QueryClient) {
  const wrapper = ({ children }: { children: React.ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  )
  return renderHook(
    () => ({
      saver: useEntrySaver(),
      heart: useListMember({ listId: 'favorites', entryId: 'a', included: false }),
    }),
    { wrapper }
  ).result
}

function cachedHearts(client: QueryClient) {
  const list = client.getQueryData<{ pages: { entries: EntryResponse[] }[] }>(LIST_KEY)
  return {
    detail: client.getQueryData<EntryResponse>(['entry', 'a'])?.is_favorite,
    list: list?.pages[0].entries[0].is_favorite,
  }
}

describe('useListMember con Favoritas', () => {
  let client: QueryClient

  beforeEach(() => {
    vi.clearAllMocks()
    vi.mocked(listService.setListMember).mockResolvedValue()
    client = createTestQueryClient()
    client.setQueryData(LIST_KEY, { pages: [{ entries: [entry] }], pageParams: [1] })
  })

  it.each([
    ['desde la ficha', true],
    ['desde la biblioteca, sin haber abierto la ficha', false],
  ])('un guardado que responde tarde no pisa el corazón %s', async (_where, opened) => {
    if (opened) client.setQueryData(['entry', 'a'], entry)
    let respond = (_entry: EntryResponse): void => undefined
    vi.mocked(entryService.updateEntry).mockReturnValue(
      new Promise((resolve) => (respond = resolve))
    )
    const result = renderHeart(client)

    act(() => result.current.saver.change(entry, { current_progress: 3 }))
    act(() => result.current.heart.toggle())
    await waitFor(() => expect(cachedHearts(client).list).toBe(true))
    // El servidor preparó esta respuesta antes de guardar el corazón.
    await act(async () =>
      respond({ ...entry, current_progress: 3, updated_at: '2026-01-02T00:00:00Z' })
    )

    await waitFor(() =>
      expect(client.getQueryData<EntryResponse>(['entry', 'a'])?.current_progress).toBe(3)
    )
    expect(cachedHearts(client)).toEqual({ detail: true, list: true })
  })

  describe('y la copia sin conexión', () => {
    let keeper: ReturnType<typeof keepOfflineLibrary>

    beforeEach(() => {
      vi.useFakeTimers()
      setAccessToken(`cabecera.${btoa(JSON.stringify({ sub: 'ana' }))}.firma`)
      vi.mocked(entryService.getEntries).mockResolvedValue({
        entries: [entry],
        total_pages: 1,
      } as never)
      client.setQueryData(['entry', 'a'], entry)
      keeper = keepOfflineLibrary(client)
    })

    afterEach(() => {
      keeper.stop()
      clearAccessToken()
      vi.useRealTimers()
    })

    it('un corazón no la vuelve a descargar; un cambio de progreso, sí', async () => {
      const result = renderHeart(client)
      act(() => result.current.heart.toggle())
      await act(async () => void (await vi.advanceTimersByTimeAsync(2000)))
      expect(cachedHearts(client)).toEqual({ detail: true, list: true })
      expect(entryService.getEntries).not.toHaveBeenCalled()

      vi.mocked(entryService.updateEntry).mockResolvedValue({ ...entry, current_progress: 3 })
      act(() => result.current.saver.change(entry, { current_progress: 3 }))
      await act(async () => void (await vi.advanceTimersByTimeAsync(2000)))
      expect(entryService.getEntries).toHaveBeenCalledTimes(1)
    })
  })
})
