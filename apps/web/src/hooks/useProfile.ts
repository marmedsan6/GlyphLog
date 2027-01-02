import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { deleteAvatar, getProfile, updateProfile, uploadAvatar } from '@/services/profile.service'
import type { AvatarUploadResponse, UserProfileResponse, UserProfileUpdate } from '@/types'

export const PROFILE_QUERY_KEY = 'profile'

// `fresh` lo pide otra vez al abrir la pantalla: que el correo esté confirmado o la cuenta
// suspendida cambia desde fuera de esta pestaña.
export function useProfile({ enabled = true, fresh = false } = {}) {
  return useQuery<UserProfileResponse, Error>({
    queryKey: [PROFILE_QUERY_KEY],
    queryFn: getProfile,
    enabled,
    staleTime: fresh ? 0 : 10 * 60 * 1000, // 10 minutos - el perfil cambia raramente
  })
}

export function useUpdateProfile() {
  const queryClient = useQueryClient()

  return useMutation<UserProfileResponse, Error, UserProfileUpdate>({
    mutationFn: updateProfile,
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] })
    },
  })
}

export function useUploadAvatar() {
  const queryClient = useQueryClient()

  return useMutation<AvatarUploadResponse, Error, File>({
    mutationFn: uploadAvatar,
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] })
    },
  })
}

export function useDeleteAvatar() {
  const queryClient = useQueryClient()

  return useMutation<UserProfileResponse, Error>({
    mutationFn: deleteAvatar,
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] })
    },
  })
}
