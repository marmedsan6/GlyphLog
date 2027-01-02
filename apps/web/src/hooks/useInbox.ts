import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  getInbox,
  getInboxScreenshot,
  liftSuspension,
  markInboxDone,
  resolveForumReport,
  resolveReport,
  type ForumInboxReport,
  type ForumReportAction,
  type InboxReport,
  type ReportAction,
} from '@/services/feedback.service'
import { COMMENTS_QUERY_KEY } from './useComments'
import { FORUM_QUERY_KEY } from './useForum'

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

// Moderar cambia también lo que se ve en las fichas y en el foro.
function useModeration<T>(mutationFn: (input: T) => Promise<void>) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: [INBOX_QUERY_KEY], exact: true }),
        queryClient.invalidateQueries({ queryKey: [COMMENTS_QUERY_KEY] }),
        queryClient.invalidateQueries({ queryKey: [FORUM_QUERY_KEY] }),
      ]),
  })
}

export const useResolveReport = (report: InboxReport) =>
  useModeration((action: ReportAction) => resolveReport(report, action))
export const useResolveForumReport = (report: ForumInboxReport) =>
  useModeration((action: ForumReportAction) => resolveForumReport(report, action))
export const useLiftSuspension = () => useModeration(liftSuspension)
