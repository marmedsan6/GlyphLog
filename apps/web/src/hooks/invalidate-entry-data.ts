import type { QueryClient } from '@tanstack/react-query'
import { ENTRIES_QUERY_KEY } from './useEntries'
import { HOME_ME_QUERY_KEY } from './useHome'
import { LISTS_QUERY_KEY } from './useLists'
import { PROGRESS_HISTORY_QUERY_KEY } from './useProgressHistory'
import { SEARCH_ENTRIES_QUERY_KEY } from './useSearchEntries'
import { STATS_QUERY_KEY } from './useStats'

// Todo lo que se calcula a partir de las entradas, salvo la propia ficha.
export function invalidateEntryData(queryClient: QueryClient, entryId?: string) {
  return Promise.all(
    [
      [ENTRIES_QUERY_KEY],
      HOME_ME_QUERY_KEY,
      [STATS_QUERY_KEY],
      [SEARCH_ENTRIES_QUERY_KEY],
      [LISTS_QUERY_KEY],
      entryId ? [PROGRESS_HISTORY_QUERY_KEY, entryId] : [PROGRESS_HISTORY_QUERY_KEY],
    ].map((queryKey) => queryClient.invalidateQueries({ queryKey }))
  )
}
