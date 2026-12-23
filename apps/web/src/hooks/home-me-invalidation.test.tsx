import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest'
import { act, renderHook, waitFor } from '@testing-library/react'
import { QueryClient } from '@tanstack/react-query'
import { deleteEntry, resetProgress, updateEntry, updateProgress } from '@/services/entry.service'
import { TestQueryProvider } from '@/test/query-client-provider'
import type { EntryResponse, EntryUpdateFormData } from '@/types'
import { HOME_ME_QUERY_KEY } from './useHome'
import { useDeleteEntry } from './useDeleteEntry'
import { useQuickProgress } from './useQuickProgress'
import { useResetProgress } from './useResetProgress'
import { useUpdateEntry } from './useUpdateEntry'
import { useUpdateProgress } from './useUpdateProgress'

vi.mock('@/services/entry.service')

// «Sigues viendo», «Tu ritmo» y «En tu lista» salen de /home/me: cualquier cambio en una
// entrada tiene que refrescarlo para que la portada no quede desfasada.
const entry = { id: 'entry-1', type: 'anime' } as EntryResponse

describe('cambios en una entrada refrescan /home/me', () => {
  let invalidate: MockInstance<QueryClient['invalidateQueries']>

  beforeEach(() => {
    invalidate = vi.spyOn(QueryClient.prototype, 'invalidateQueries')
    vi.mocked(updateProgress).mockResolvedValue(entry)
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

  it('al marcar progreso', async () => {
    const { result } = renderHook(() => useUpdateProgress('entry-1'), {
      wrapper: TestQueryProvider,
    })
    await expectHomeMeInvalidated(() =>
      result.current.mutateAsync({ new_value: 3, note: null, mark_completed: false })
    )
  })

  it('al marcar progreso rápido', async () => {
    const { result } = renderHook(() => useQuickProgress(), { wrapper: TestQueryProvider })
    await expectHomeMeInvalidated(() =>
      result.current.mutateAsync({ entryId: 'entry-1', newValue: 3 })
    )
  })

  it('al editar', async () => {
    const { result } = renderHook(() => useUpdateEntry('entry-1'), {
      wrapper: TestQueryProvider,
    })
    await expectHomeMeInvalidated(() =>
      result.current.mutateAsync({ title: 'Otro' } as EntryUpdateFormData)
    )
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
