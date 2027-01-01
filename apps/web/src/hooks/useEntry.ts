import { queryOptions, useQueries, useQuery } from '@tanstack/react-query'
import { getEntry } from '@/services/entry.service'
import type { EntryListItem } from '@/types'

function entryOptions(id: string) {
  return queryOptions({
    queryKey: ['entry', id],
    queryFn: () => getEntry(id),
    enabled: Boolean(id),
    staleTime: 60_000,
  })
}

export function useEntry(id: string) {
  return useQuery(entryOptions(id))
}

/**
 * Pone al día las entradas que siguen a la vista aunque su lista ya no las traiga, como una recién
 * completada en «Sigue por aquí». Sin esto se pintaría para siempre la copia de cuando estaban.
 * Al guardarla, la entrada ya queda en la caché: lo normal es que no haya que pedir nada.
 */
export function useFreshEntries(shown: EntryListItem[], listed: EntryListItem[]): EntryListItem[] {
  const listedIds = new Set(listed.map((entry) => entry.id))
  const left = shown.filter((entry) => !listedIds.has(entry.id))
  const results = useQueries({ queries: left.map((entry) => entryOptions(entry.id)) })
  const fresh = new Map(results.flatMap(({ data }) => (data ? [[data.id, data] as const] : [])))
  return shown.map((entry) => fresh.get(entry.id) ?? entry)
}
