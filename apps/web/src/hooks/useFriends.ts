import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  acceptFriend,
  blockPerson,
  getFriends,
  getPublicProfile,
  removeFriend,
  requestFriend,
  unblockPerson,
} from '@/services/community.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { toast } from './use-toast'
import { COMMENTS_QUERY_KEY } from './useComments'
import { FORUM_QUERY_KEY } from './useForum'

const FRIENDS_QUERY_KEY = 'friends'
const PUBLIC_PROFILE_QUERY_KEY = 'public-profile'

export function useFriends() {
  return useQuery({ queryKey: [FRIENDS_QUERY_KEY], queryFn: getFriends, staleTime: 0 })
}

export function usePublicProfile(username: string) {
  return useQuery({
    queryKey: [PUBLIC_PROFILE_QUERY_KEY, username.toLowerCase()],
    queryFn: () => getPublicProfile(username),
    enabled: username !== '',
    staleTime: 0,
  })
}

// Cada acción cambia a la vez la lista de amigos y lo que se ve de esa persona.
function usePersonAction<T>(
  action: (username: string) => Promise<T>,
  errorTitle: string,
  alsoChanges: string[] = []
) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: action,
    onError: (error) =>
      toast({
        variant: 'destructive',
        title: errorTitle,
        description: getSaveErrorMessage(error),
      }),
    // También si falla: suele ser que la otra persona ya lo había cambiado.
    onSettled: () =>
      Promise.all(
        [FRIENDS_QUERY_KEY, PUBLIC_PROFILE_QUERY_KEY, ...alsoChanges].map((key) =>
          queryClient.invalidateQueries({ queryKey: [key] })
        )
      ),
  })
}

export const useRequestFriend = () =>
  usePersonAction(requestFriend, 'No se ha podido enviar la solicitud')
export const useAcceptFriend = () =>
  usePersonAction(acceptFriend, 'No se ha podido aceptar la solicitud')
export const useRemoveFriend = () => usePersonAction(removeFriend, 'No se ha podido guardar')
export const useBlockPerson = () =>
  usePersonAction(blockPerson, 'No se ha podido bloquear', [COMMENTS_QUERY_KEY, FORUM_QUERY_KEY])
export const useUnblockPerson = () =>
  usePersonAction(unblockPerson, 'No se ha podido desbloquear', [
    COMMENTS_QUERY_KEY,
    FORUM_QUERY_KEY,
  ])
