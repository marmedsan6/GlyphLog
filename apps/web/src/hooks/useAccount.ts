import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { DEVICES_QUERY_KEY } from '@/hooks/use-devices'
import { PROFILE_QUERY_KEY } from '@/hooks/useProfile'
import {
  changePassword,
  listSessions,
  renewRecoveryCode,
  requestEmailConfirmation,
  revokeSession,
} from '@/services/account.service'
import { unlinkGoogle } from '@/services/auth.service'

const SESSIONS_QUERY_KEY = 'sessions'

export function useSessions() {
  return useQuery({ queryKey: [SESSIONS_QUERY_KEY], queryFn: listSessions })
}

export function useRevokeSession() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: revokeSession,
    // También si falla: un 404 significa que ya estaba cerrada y la lista es vieja.
    onSettled: () => queryClient.invalidateQueries({ queryKey: [SESSIONS_QUERY_KEY] }),
  })
}

export function useChangePassword() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: changePassword,
    // El servidor cierra las demás sesiones, desconecta los dispositivos y crea otro código.
    onSuccess: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] }),
        queryClient.invalidateQueries({ queryKey: [SESSIONS_QUERY_KEY] }),
        queryClient.invalidateQueries({ queryKey: [DEVICES_QUERY_KEY] }),
      ])
    },
  })
}

export function useRenewRecoveryCode() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: renewRecoveryCode,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] }),
  })
}

export function useRequestEmailConfirmation() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: requestEmailConfirmation,
    // Un 409 significa que ya está confirmado y el perfil es viejo.
    onError: () => queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] }),
  })
}

export function useUnlinkGoogle() {
  const queryClient = useQueryClient()

  return useMutation({
    mutationFn: unlinkGoogle,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] }),
  })
}
