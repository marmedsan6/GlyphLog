import { beforeEach, describe, expect, it, vi } from 'vitest'
import { act, renderHook, waitFor } from '@testing-library/react'
import { useSectionEntries, type SectionQueryOptions } from './useEntries'
import { getEntries } from '@/services/entry.service'
import { TestQueryProvider } from '@/test/query-client-provider'
import type { EntryListItem, PaginatedEntryResponse } from '@/types'

vi.mock('@/services/entry.service')

const mockGetEntries = vi.mocked(getEntries)
const counts = { watching: 3, plan_to_watch: 0, completed: 0, on_hold: 0, dropped: 0 }

function makeResponse(ids: string[], page = 1, totalPages = 1): PaginatedEntryResponse {
  return {
    entries: ids.map((id) => ({ id }) as EntryListItem),
    total: 3,
    page,
    limit: 2,
    total_pages: totalPages,
    status_counts: counts,
  }
}

const options: SectionQueryOptions = {
  status: 'watching',
  filters: { type: 'anime', search: 'fri', sortBy: 'updated_at', sortOrder: 'desc' },
  pageSize: 2,
}

function renderSection(overrides: Partial<SectionQueryOptions> = {}) {
  return renderHook(() => useSectionEntries({ ...options, ...overrides }), {
    wrapper: TestQueryProvider,
  })
}

describe('useSectionEntries', () => {
  beforeEach(() => {
    mockGetEntries.mockReset()
  })

  it('pide un estado con los filtros y devuelve los recuentos', async () => {
    mockGetEntries.mockResolvedValue(makeResponse(['a', 'b']))

    const { result } = renderSection()

    await waitFor(() => expect(result.current.isLoading).toBe(false))
    expect(mockGetEntries).toHaveBeenCalledWith({
      status: 'watching',
      type: 'anime',
      search: 'fri',
      sort_by: 'updated_at',
      sort_order: 'desc',
      page: 1,
      limit: 2,
    })
    expect(result.current.counts).toEqual(counts)
    expect(result.current.hasMore).toBe(false)
  })

  it('acumula las tandas sin repetir entradas', async () => {
    mockGetEntries.mockImplementation(async (params) =>
      params?.page === 2 ? makeResponse(['b', 'c'], 2, 2) : makeResponse(['a', 'b'], 1, 2)
    )

    const { result } = renderSection()
    await waitFor(() => expect(result.current.hasMore).toBe(true))
    act(() => result.current.loadMore())

    await waitFor(() =>
      expect(result.current.entries.map((entry) => entry.id)).toEqual(['a', 'b', 'c'])
    )
    expect(result.current.hasMore).toBe(false)
  })

  it('no pide nada si la sección está plegada', () => {
    renderSection({ enabled: false })

    expect(mockGetEntries).not.toHaveBeenCalled()
  })

  it('expone el error', async () => {
    mockGetEntries.mockRejectedValue(new Error('Network error'))

    const { result } = renderSection()

    await waitFor(() => expect(result.current.isError).toBe(true))
    expect(result.current.entries).toEqual([])
  })
})
