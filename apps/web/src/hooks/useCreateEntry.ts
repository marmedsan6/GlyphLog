import { useMutation, useQueryClient } from '@tanstack/react-query'
import { createEntry } from '@/services/entry.service'
import type { EntryCreate, EntryResponse } from '@/types'
import { ENTRIES_QUERY_KEY } from './useEntries'
import { ENTRY_DETAILS_QUERY_KEY } from './useEntryDetails'
import { HOME_ME_QUERY_KEY } from './useHome'
import { LISTING_QUERY_KEY } from './useListing'

export interface CreateEntryCallbacks {
  onSuccess?: (entry: EntryResponse) => void
  onError?: (error: Error) => void
}

// Los callbacks se pasan aquí (y no a `mutate`) para que se ejecuten aunque el
// componente que lanzó el alta ya no esté montado, p. ej. tras cambiar de pestaña
// en la portada mientras se guarda.
export function useCreateEntry({ onSuccess, onError }: CreateEntryCallbacks = {}) {
  const queryClient = useQueryClient()

  return useMutation<EntryResponse, Error, EntryCreate>({
    mutationFn: createEntry,
    onSuccess: (entry) => {
      // Invalidamos todas las queries de listado para que, al volver a la
      // colección, la nueva entrada aparezca sin necesidad de refrescar.
      void queryClient.invalidateQueries({ queryKey: [ENTRIES_QUERY_KEY] })
      // Y la capa personal de la portada, para que lo añadido pase a «En tu lista».
      void queryClient.invalidateQueries({ queryKey: HOME_ME_QUERY_KEY })
      // En las fichas, lo relacionado marca lo que ya tienes.
      void queryClient.invalidateQueries({ queryKey: [ENTRY_DETAILS_QUERY_KEY] })
      // En los listados del chat la tarjeta ya enseña lo recién añadido: basta con que se
      // vuelvan a pedir la próxima vez que se abran.
      void queryClient.invalidateQueries({ queryKey: [LISTING_QUERY_KEY], refetchType: 'none' })
      onSuccess?.(entry)
    },
    onError,
  })
}
