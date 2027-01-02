import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { getInbox, getInboxScreenshot, markInboxDone } from '@/services/feedback.service'

const INBOX_QUERY_KEY = 'inbox'

export function useInbox() {
  return useQuery({ queryKey: [INBOX_QUERY_KEY], queryFn: getInbox, staleTime: 0 })
}

export function useInboxScreenshot(id: string) {
  return useQuery({
    queryKey: [INBOX_QUERY_KEY, id, 'screenshot'],
    queryFn: () => getInboxScreenshot(id),
    // Es un dato de otra persona: no se queda en memoria al cerrarla.
    gcTime: 0,
  })
}

export function useMarkInboxDone() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: markInboxDone,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [INBOX_QUERY_KEY], exact: true }),
  })
}
