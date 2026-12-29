import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { getEntryDetails, linkEntry } from '@/services/entry.service'
import type { EntryDetails, EntryResponse } from '@/types'
import { invalidateEntryData } from './invalidate-entry-data'

export const ENTRY_DETAILS_QUERY_KEY = 'entry-details' as const

// Lo que los catálogos saben de la obra. Va aparte de la entrada: el seguimiento no lo espera.
export function useEntryDetails(id: string) {
  const queryClient = useQueryClient()

  return useQuery<EntryDetails, Error>({
    queryKey: [ENTRY_DETAILS_QUERY_KEY, id],
    queryFn: async () => {
      const details = await getEntryDetails(id)
      // Si la obra ha crecido, la API ya ha subido el total de la entrada.
      const total = details.overview?.total
      const entry = queryClient.getQueryData<EntryResponse>(['entry', id])
      if (entry && total != null && total !== entry.progress_total) {
        await queryClient.invalidateQueries({ queryKey: ['entry', id] })
      }
      return details
    },
    staleTime: 60_000,
    retry: false,
  })
}

export function useLinkEntry(id: string) {
  const queryClient = useQueryClient()

  return useMutation<EntryResponse, Error, string>({
    mutationFn: (externalId) => linkEntry(id, externalId),
    onSuccess: async (entry) => {
      queryClient.setQueryData(['entry', id], entry)
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: [ENTRY_DETAILS_QUERY_KEY] }),
        invalidateEntryData(queryClient, id),
      ])
    },
  })
}
