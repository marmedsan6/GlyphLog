import {
  useMutation,
  useMutationState,
  useQueryClient,
  type InfiniteData,
  type QueryClient,
} from '@tanstack/react-query'
import { withoutOfflineRefresh } from '@/lib/offline-library'
import {
  FAVORITES_LIST_ID,
  setListMember,
  type ListMembership,
  type ListPage,
} from '@/services/list.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import type { EntryListItem, EntryResponse, PaginatedEntryResponse } from '@/types'
import { toast } from './use-toast'
import { ENTRIES_QUERY_KEY } from './useEntries'
import { ENTRY_LISTS_QUERY_KEY, LIST_DETAIL_QUERY_KEY, LISTS_QUERY_KEY } from './useLists'

const FAVORITE_TOAST_MS = 2600
let favoriteToast: ReturnType<typeof toast> | null = null

// Un solo aviso de favoritas a la vez: varios corazones seguidos no echan de la pantalla un
// fallo de guardado que esté esperando respuesta.
function notifyFavorite(included: boolean): void {
  favoriteToast?.dismiss()
  favoriteToast = toast({
    title: included ? 'En favoritas' : 'Fuera de favoritas',
    duration: FAVORITE_TOAST_MS,
  })
}

function markFavorite(queryClient: QueryClient, entryId: string, included: boolean): void {
  const mark = <T extends Pick<EntryListItem, 'id' | 'is_favorite'>>(entry: T): T =>
    entry.id === entryId ? { ...entry, is_favorite: included } : entry

  withoutOfflineRefresh(() => {
    queryClient.setQueryData<EntryResponse>(['entry', entryId], (entry) => entry && mark(entry))
    queryClient.setQueriesData<InfiniteData<PaginatedEntryResponse>>(
      { queryKey: [ENTRIES_QUERY_KEY] },
      (data) =>
        data && {
          ...data,
          pages: data.pages.map((page) => ({ ...page, entries: page.entries.map(mark) })),
        }
    )
  })
  queryClient.setQueriesData<InfiniteData<ListPage>>(
    { queryKey: LIST_DETAIL_QUERY_KEY },
    (data) =>
      data && {
        ...data,
        pages: data.pages.map((page) => ({ ...page, entries: page.entries.map(mark) })),
      }
  )
  // Una recarga que ya estuviera en camino traería el corazón de antes: se pide otra vez.
  for (const queryKey of [['entry', entryId], [ENTRIES_QUERY_KEY]]) {
    void queryClient.invalidateQueries({
      queryKey,
      predicate: (query) => query.state.fetchStatus === 'fetching',
    })
  }
}

interface ListMemberOptions {
  listId: string
  entryId: string
  // Lo que dice el servidor.
  included: boolean
}

/**
 * Si una obra está en una lista, y cómo cambiarlo. Responde al momento: mientras el cambio viaja
 * se pinta encima de los datos del servidor, así que si falla basta con olvidarlo para volver
 * atrás. Los toques seguidos sobre la misma obra salen en orden, de uno en uno.
 */
export function useListMember({ listId, entryId, included }: ListMemberOptions) {
  const queryClient = useQueryClient()
  const mutationKey = ['list-member', listId, entryId]
  const isFavorites = listId === FAVORITES_LIST_ID

  const pending = useMutationState({
    filters: { mutationKey, exact: true, status: 'pending' },
    select: (mutation) => mutation.state.variables as boolean,
  })

  const { mutate } = useMutation({
    mutationKey,
    scope: { id: mutationKey.join('/') },
    mutationFn: (next: boolean) => setListMember(listId, entryId, next),
    onSuccess: (_, next) => {
      if (isFavorites) {
        markFavorite(queryClient, entryId, next)
        notifyFavorite(next)
      } else {
        queryClient.setQueryData<ListMembership[]>([...ENTRY_LISTS_QUERY_KEY, entryId], (lists) =>
          lists?.map((list) => (list.id === listId ? { ...list, included: next } : list))
        )
      }
      void queryClient.invalidateQueries({ queryKey: [LISTS_QUERY_KEY] })
    },
    onError: (error, next) => {
      const where = isFavorites ? 'favoritas' : 'la lista'
      toast({
        variant: 'destructive',
        title: `No se ha podido ${next ? 'añadir a' : 'quitar de'} ${where}`,
        description: getSaveErrorMessage(error),
      })
    },
  })

  const shown = pending.at(-1) ?? included
  return { included: shown, isPending: pending.length > 0, toggle: () => mutate(!shown) }
}
