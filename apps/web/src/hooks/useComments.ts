import {
  keepPreviousData,
  useInfiniteQuery,
  useMutation,
  useQueryClient,
} from '@tanstack/react-query'
import {
  deleteComment,
  getComments,
  reportComment,
  saveComment,
  type CommentWrite,
  type ReportReason,
} from '@/services/community.service'
import type { EntryResponse } from '@/types'

export const COMMENTS_QUERY_KEY = 'comments'
const PAGE_SIZE = 20

/** Solo una obra del catálogo tiene comentarios: las escritas a mano no comparten ficha. */
export function useComments(entry: Pick<EntryResponse, 'id' | 'external_id' | 'updated_at'>) {
  return useInfiniteQuery({
    // Con el progreso cambia si ya se puede comentar, y con el vínculo, de qué obra son.
    queryKey: [COMMENTS_QUERY_KEY, entry.id, entry.external_id, entry.updated_at],
    queryFn: ({ pageParam }) => getComments(entry.id, pageParam, PAGE_SIZE),
    initialPageParam: 1,
    getNextPageParam: (last) => (last.page < last.total_pages ? last.page + 1 : undefined),
    enabled: entry.external_id != null,
    placeholderData: keepPreviousData,
    // Son de otras personas: al volver a la ficha puede haber nuevos.
    staleTime: 0,
  })
}

export function useSaveComment(entryId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: CommentWrite) => saveComment(entryId, body),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [COMMENTS_QUERY_KEY, entryId] }),
  })
}

export function useDeleteComment(entryId: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: () => deleteComment(entryId),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [COMMENTS_QUERY_KEY, entryId] }),
  })
}

export function useReportComment(commentId: string) {
  return useMutation({ mutationFn: (reason: ReportReason) => reportComment(commentId, reason) })
}
