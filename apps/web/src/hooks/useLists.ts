import {
  keepPreviousData,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import {
  createList,
  deleteList,
  getEntryLists,
  getList,
  getListGenres,
  getLists,
  previewList,
  updateList,
  type ListFilters,
  type ListMembership,
  type ListSummary,
  type ListUpdate,
} from '@/services/list.service'

export const LISTS_QUERY_KEY = 'lists' as const
export const LIST_DETAIL_QUERY_KEY = [LISTS_QUERY_KEY, 'detail'] as const
export const ENTRY_LISTS_QUERY_KEY = [LISTS_QUERY_KEY, 'entry'] as const

// Cualquier cambio en una obra puede moverla de una lista con filtros: se vuelve a preguntar
// cada vez que se abre una pantalla de listas.
const ALWAYS_STALE = { staleTime: 0 }
// Divisible por 3, que es lo que cabe en una fila del móvil.
const LIST_PAGE_SIZE = 60

export function useLists() {
  return useQuery({ queryKey: [LISTS_QUERY_KEY, 'all'], queryFn: getLists, ...ALWAYS_STALE })
}

export function useList(id: string) {
  return useInfiniteQuery({
    queryKey: [...LIST_DETAIL_QUERY_KEY, id],
    queryFn: ({ pageParam }) => getList(id, pageParam, LIST_PAGE_SIZE),
    initialPageParam: 1,
    getNextPageParam: (last) => (last.page < last.total_pages ? last.page + 1 : undefined),
    ...ALWAYS_STALE,
  })
}

export function useListPreview(filters: ListFilters, enabled: boolean) {
  return useQuery({
    queryKey: [LISTS_QUERY_KEY, 'preview', filters],
    queryFn: () => previewList(filters),
    placeholderData: keepPreviousData,
    enabled,
    ...ALWAYS_STALE,
  })
}

export function useListGenres() {
  return useQuery({
    queryKey: [LISTS_QUERY_KEY, 'genres'],
    queryFn: getListGenres,
    ...ALWAYS_STALE,
  })
}

// Las listas que llena la persona, y en cuáles está esta obra.
export function useEntryLists(entryId: string, enabled: boolean) {
  return useQuery({
    queryKey: [...ENTRY_LISTS_QUERY_KEY, entryId],
    queryFn: () => getEntryLists(entryId),
    enabled,
    ...ALWAYS_STALE,
  })
}

export function useCreateList() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: createList,
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: [LISTS_QUERY_KEY] }),
  })
}

export function useUpdateList(id: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: ListUpdate) => updateList(id, body),
    // Lo que no está en pantalla se corrige ya, para que no enseñe un momento el nombre de antes.
    // Las obras de la lista se vuelven a pedir, y se espera a que lleguen para salir de la edición.
    onSuccess: async (saved) => {
      queryClient.setQueryData<ListSummary[]>([LISTS_QUERY_KEY, 'all'], (lists) =>
        lists?.map((list) => (list.id === id ? saved : list))
      )
      queryClient.setQueriesData<ListMembership[]>({ queryKey: ENTRY_LISTS_QUERY_KEY }, (lists) =>
        lists?.map((list) => (list.id === id ? { ...list, name: saved.name } : list))
      )
      await queryClient.invalidateQueries({ queryKey: [LISTS_QUERY_KEY] })
    },
  })
}

export function useDeleteList() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: deleteList,
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: [...LIST_DETAIL_QUERY_KEY, id] })
      void queryClient.invalidateQueries({ queryKey: [LISTS_QUERY_KEY] })
    },
  })
}
