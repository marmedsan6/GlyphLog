import { useMutation, useQueryClient } from '@tanstack/react-query'
import { correctEntry } from '@/services/entry.service'
import type { EntryCorrection, EntryResponse } from '@/types'
import { invalidateEntryData } from './invalidate-entry-data'

// «Corregir datos». El seguimiento (estado, progreso, nota y notas) va por useEntrySaver.
export function useUpdateEntry(id: string) {
  const queryClient = useQueryClient()

  return useMutation<EntryResponse, Error, EntryCorrection>({
    mutationFn: (data) => correctEntry(id, data),
    onSuccess: async (entry) => {
      queryClient.setQueryData(['entry', id], entry)
      await queryClient.invalidateQueries({ queryKey: ['entry', id] })
      await invalidateEntryData(queryClient, id)
    },
  })
}
