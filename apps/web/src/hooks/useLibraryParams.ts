import { useSearchParams } from 'react-router-dom'
import { parseLibraryParams, withLibraryParams } from '@/utils/library-params'
import type { EntryStatus, EntryType, SortField, SortOrder } from '@/types'

export function useLibraryParams() {
  const [searchParams, setSearchParams] = useSearchParams()

  function set(changes: Record<string, string | null>): void {
    setSearchParams(withLibraryParams(searchParams, changes))
  }

  return {
    ...parseLibraryParams(searchParams),
    setType: (type: EntryType | null) => set({ type }),
    setStatus: (status: EntryStatus | null) => set({ status }),
    setSort: (sortBy: SortField, sortOrder: SortOrder) =>
      set({ sort_by: sortBy, sort_order: sortOrder }),
    clearSearch: () => set({ search: null }),
    clearFilters: () => set({ type: null, status: null, search: null }),
  }
}
