import {
  keepPreviousData,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
  type InfiniteData,
  type QueryClient,
} from '@tanstack/react-query'
import {
  createForumPost,
  createForumReply,
  deleteForumPost,
  deleteForumReply,
  getForumOverview,
  getForumPost,
  getForumPosts,
  getForumReplies,
  setForumVote,
  updateForumPost,
  updateForumReply,
  type ForumFilters,
  type ForumPage,
  type ForumPost,
  type ForumPostWrite,
} from '@/services/forum.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { toast } from './use-toast'

export const FORUM_QUERY_KEY = 'forum'
const POSTS = [FORUM_QUERY_KEY, 'posts'] as const
const OVERVIEW = [FORUM_QUERY_KEY, 'overview'] as const
const postKey = (id: string) => [FORUM_QUERY_KEY, 'post', id] as const
const repliesKey = (id: string) => [FORUM_QUERY_KEY, 'replies', id] as const

const PAGE_SIZE = 20
const REPLIES_PAGE_SIZE = 50

const nextPage = (last: { page: number; total_pages: number }) =>
  last.page < last.total_pages ? last.page + 1 : undefined

// Todo lo del foro es de otras personas: al volver a una pantalla puede haber cambiado.
export function useForumOverview() {
  return useQuery({ queryKey: OVERVIEW, queryFn: getForumOverview, staleTime: 0 })
}

export function useForumPosts(filters: ForumFilters) {
  return useInfiniteQuery({
    queryKey: [...POSTS, filters],
    queryFn: ({ pageParam }) => getForumPosts(filters, pageParam, PAGE_SIZE),
    initialPageParam: 1,
    getNextPageParam: nextPage,
    placeholderData: keepPreviousData,
    staleTime: 0,
  })
}

export function useForumPost(id: string) {
  return useQuery({
    queryKey: postKey(id),
    queryFn: () => getForumPost(id),
    staleTime: 0,
  })
}

export function useForumReplies(postId: string) {
  return useInfiniteQuery({
    queryKey: repliesKey(postId),
    queryFn: ({ pageParam }) => getForumReplies(postId, pageParam, REPLIES_PAGE_SIZE),
    initialPageParam: 1,
    getNextPageParam: nextPage,
    staleTime: 0,
  })
}

const refreshLists = (queryClient: QueryClient) =>
  Promise.all([
    queryClient.invalidateQueries({ queryKey: POSTS }),
    queryClient.invalidateQueries({ queryKey: OVERVIEW }),
  ])

/** Con id, edita esa publicación. */
export function useSaveForumPost(id?: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (body: ForumPostWrite) => (id ? updateForumPost(id, body) : createForumPost(body)),
    onSuccess: (post) => {
      queryClient.setQueryData(postKey(post.id), post)
      void refreshLists(queryClient)
    },
  })
}

export function useDeleteForumPost(id: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: () => deleteForumPost(id),
    // La propia no se vuelve a pedir: ya no está.
    onSuccess: () => refreshLists(queryClient),
  })
}

// Responder cambia la conversación, el recuento de la publicación y su sitio en la lista.
function useReplyMutation<T>(postId: string, mutationFn: (input: T) => Promise<unknown>) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: async () => {
      void refreshLists(queryClient)
      void queryClient.invalidateQueries({ queryKey: postKey(postId) })
      await queryClient.invalidateQueries({ queryKey: repliesKey(postId) })
    },
  })
}

export const useCreateForumReply = (postId: string) =>
  useReplyMutation(postId, (text: string) => createForumReply(postId, text))
export const useUpdateForumReply = (postId: string, id: string) =>
  useReplyMutation(postId, (text: string) => updateForumReply(id, text))
export const useDeleteForumReply = (postId: string, id: string) =>
  useReplyMutation(postId, () => deleteForumReply(id))

function withVote<T extends { id: string; voted: boolean; votes: number }>(
  post: T,
  id: string,
  voted: boolean
): T {
  if (post.id !== id || post.voted === voted) return post
  return { ...post, voted, votes: post.votes + (voted ? 1 : -1) }
}

function writeVote(queryClient: QueryClient, id: string, voted: boolean): void {
  queryClient.setQueryData<ForumPost>(postKey(id), (post) => post && withVote(post, id, voted))
  queryClient.setQueriesData<InfiniteData<ForumPage>>(
    { queryKey: POSTS },
    (data) =>
      data && {
        ...data,
        pages: data.pages.map((page) => ({
          ...page,
          posts: page.posts.map((post) => withVote(post, id, voted)),
        })),
      }
  )
}

/** El voto se ve al momento, sin volver a pedir la lista: reordenarla movería lo que se lee. */
export function useForumVote(id: string) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (voted: boolean) => setForumVote(id, voted),
    onMutate: async (voted) => {
      // Una respuesta en camino traería el recuento de antes. Solo estas dos: cancelar la primera
      // carga de las respuestas las dejaría sin llegar nunca.
      await Promise.all([
        queryClient.cancelQueries({ queryKey: POSTS }),
        queryClient.cancelQueries({ queryKey: postKey(id) }),
      ])
      writeVote(queryClient, id, voted)
    },
    onError: (error, voted) => {
      writeVote(queryClient, id, !voted)
      toast({
        variant: 'destructive',
        title: 'No se ha podido votar',
        description: getSaveErrorMessage(error),
      })
    },
  })
}
