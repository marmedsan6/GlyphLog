import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  simklService,
  type SimklCallback,
  type SimklImportResult,
  type SimklPreview,
  type SimklStatus,
} from '@/services/simkl.service'
import { invalidateEntryData } from './invalidate-entry-data'

export const SIMKL_QUERY_KEY = ['simkl'] as const

export function useSimklStatus(enabled = true) {
  return useQuery<SimklStatus, Error>({
    queryKey: SIMKL_QUERY_KEY,
    queryFn: simklService.status,
    enabled,
  })
}

export function useConnectSimkl() {
  return useMutation<string, Error>({
    mutationFn: simklService.authorize,
    onSuccess: (url) => window.location.assign(url),
  })
}

export function useFinishSimkl() {
  const queryClient = useQueryClient()

  return useMutation<SimklStatus, Error, SimklCallback>({
    mutationFn: simklService.finish,
    onSuccess: (status) => queryClient.setQueryData(SIMKL_QUERY_KEY, status),
  })
}

export function useSendChangesToSimkl() {
  const queryClient = useQueryClient()

  return useMutation<SimklStatus, Error, boolean>({
    mutationFn: simklService.setSendChanges,
    onSuccess: (status) => queryClient.setQueryData(SIMKL_QUERY_KEY, status),
    onError: () => queryClient.invalidateQueries({ queryKey: SIMKL_QUERY_KEY }),
  })
}

export function useSimklPreview() {
  const queryClient = useQueryClient()

  return useMutation<SimklPreview, Error>({
    mutationFn: simklService.preview,
    // Al pedir la lista puede descubrirse que Simkl ha retirado el permiso, y si no hay
    // novedades el servidor ya la da por leída.
    onSettled: () => queryClient.invalidateQueries({ queryKey: SIMKL_QUERY_KEY }),
  })
}

export function useImportFromSimkl() {
  const queryClient = useQueryClient()

  return useMutation<SimklImportResult, Error, string[]>({
    mutationFn: simklService.importList,
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: SIMKL_QUERY_KEY }),
        queryClient.invalidateQueries({ queryKey: ['entry'] }),
        invalidateEntryData(queryClient),
      ]),
  })
}

export function useDisconnectSimkl() {
  const queryClient = useQueryClient()

  return useMutation<void, Error>({
    mutationFn: simklService.disconnect,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: SIMKL_QUERY_KEY }),
  })
}
