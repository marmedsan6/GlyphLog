import { keepPreviousData, useInfiniteQuery } from '@tanstack/react-query'
import { getEntries } from '@/services/entry.service'
import type { LibraryParams } from '@/utils/library-params'
import type { EntryStatus } from '@/types'

export const ENTRIES_QUERY_KEY = 'entries' as const

export interface SectionQueryOptions {
  status: EntryStatus
  filters: Pick<LibraryParams, 'type' | 'search' | 'sortBy' | 'sortOrder'>
  pageSize: number
  // Una sección plegada no pide datos.
  enabled?: boolean
}

// Las entradas de un estado, por tandas. Cada respuesta trae además los recuentos de
// los cinco estados con el mismo tipo y búsqueda.
export function useSectionEntries({
  status,
  filters,
  pageSize,
  enabled = true,
}: SectionQueryOptions) {
  const { type, search, sortBy, sortOrder } = filters

  const query = useInfiniteQuery({
    queryKey: [ENTRIES_QUERY_KEY, { status, type, search, sortBy, sortOrder, pageSize }],
    queryFn: ({ pageParam }) =>
      getEntries({
        status,
        type: type ?? undefined,
        search: search || undefined,
        sort_by: sortBy,
        sort_order: sortOrder,
        page: pageParam,
        limit: pageSize,
      }),
    initialPageParam: 1,
    getNextPageParam: (last) => (last.page < last.total_pages ? last.page + 1 : undefined),
    placeholderData: keepPreviousData,
    staleTime: 60_000,
    enabled,
  })

  // Con páginas por posición, una entrada puede repetirse si la lista cambia entre tandas.
  const byId = new Map(
    query.data?.pages.flatMap((page) => page.entries).map((entry) => [entry.id, entry])
  )

  return {
    entries: [...byId.values()],
    total: query.data?.pages[0]?.total ?? 0,
    counts: query.data?.pages[0]?.status_counts,
    isLoading: query.isLoading,
    isError: query.isError,
    hasMore: query.hasNextPage,
    isLoadingMore: query.isFetchingNextPage,
    loadMore: () => void query.fetchNextPage(),
    refetch: () => void query.refetch(),
  }
}
