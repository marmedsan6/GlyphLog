import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest'
import { act, renderHook, waitFor } from '@testing-library/react'
import { QueryClient } from '@tanstack/react-query'
import { correctEntry, deleteEntry, resetProgress, updateEntry } from '@/services/entry.service'
import { TestQueryProvider } from '@/test/query-client-provider'
import type { EntryResponse } from '@/types'
import { HOME_ME_QUERY_KEY } from './useHome'
import { useDeleteEntry } from './useDeleteEntry'
import { useEntrySaver } from './useEntrySaver'
import { useResetProgress } from './useResetProgress'
import { useUpdateEntry } from './useUpdateEntry'

vi.mock('@/services/entry.service')

// «Sigues viendo», «Tu ritmo» y «En tu lista» salen de /home/me: cualquier cambio en una
// entrada tiene que refrescarlo para que la portada no quede desfasada.
const entry = {
  id: 'entry-1',
  type: 'anime',
  title: 'Frieren',
  status: 'watching',
  current_progress: 2,
  rating: null,
  updated_at: '2026-01-01T00:00:00Z',
} as EntryResponse

describe('cambios en una entrada refrescan /home/me', () => {
  let invalidate: MockInstance<QueryClient['invalidateQueries']>

  beforeEach(() => {
    invalidate = vi.spyOn(QueryClient.prototype, 'invalidateQueries')
    vi.mocked(correctEntry).mockResolvedValue(entry)
    vi.mocked(updateEntry).mockResolvedValue(entry)
    vi.mocked(resetProgress).mockResolvedValue(entry)
    vi.mocked(deleteEntry).mockResolvedValue(undefined)
  })

  afterEach(() => {
    invalidate.mockRestore()
  })

  async function expectHomeMeInvalidated(run: () => Promise<unknown>) {
    await act(async () => {
      await run()
    })
    await waitFor(() =>
      expect(invalidate).toHaveBeenCalledWith(
        expect.objectContaining({ queryKey: HOME_ME_QUERY_KEY })
      )
    )
  }

  it('al guardar el seguimiento', async () => {
    const { result } = renderHook(() => useEntrySaver(), { wrapper: TestQueryProvider })
    await expectHomeMeInvalidated(async () => result.current.change(entry, { current_progress: 3 }))
  })

  it('al corregir los datos', async () => {
    const { result } = renderHook(() => useUpdateEntry('entry-1'), {
      wrapper: TestQueryProvider,
    })
    await expectHomeMeInvalidated(() => result.current.mutateAsync({ title: 'Otro' }))
  })

  it('al reiniciar el seguimiento', async () => {
    const { result } = renderHook(() => useResetProgress('entry-1'), {
      wrapper: TestQueryProvider,
    })
    await expectHomeMeInvalidated(() => result.current.mutateAsync({}))
  })

  it('al borrar', async () => {
    const { result } = renderHook(() => useDeleteEntry(), { wrapper: TestQueryProvider })
    await expectHomeMeInvalidated(() => result.current.mutateAsync('entry-1'))
  })
})
