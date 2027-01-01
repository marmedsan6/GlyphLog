import { useMutation, useQueryClient } from '@tanstack/react-query'
import { toast } from '@/hooks/use-toast'
import { PROFILE_QUERY_KEY, useProfile } from '@/hooks/useProfile'
import { updateProfile } from '@/services/profile.service'
import type { EntryType, UserProfileResponse } from '@/types'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { ENTRY_TYPES } from '@/utils/entry-labels'

const MUTATION_KEY = ['hidden-types']
const NONE_HIDDEN: EntryType[] = []

/**
 * Qué tipos ha dejado encendidos la persona en «¿Qué te interesa?». Van en su cuenta, así que
 * salen del perfil. Sin sesión (`enabled: false`) no se pide nada y están todos encendidos.
 */
export function useInterests({ enabled = true } = {}) {
  const profile = useProfile({ enabled })
  // La copia guardada en el dispositivo puede ser de antes de que existiera el campo.
  const hidden = (enabled && profile.data?.hidden_types) || NONE_HIDDEN
  return {
    isOn: (type: EntryType) => !hidden.includes(type),
    hidden,
    /** Todavía no se sabe: enseñar algo ahora podría obligar a quitarlo después. */
    isLoading: enabled && profile.isLoading,
    /** Sin perfil no se sabe qué estaba apagado, y guardar un cambio lo borraría. */
    canChange: profile.data !== undefined,
  }
}

/** Enciende o apaga un tipo. Se ve al momento y se guarda detrás. */
export function useToggleInterest() {
  const queryClient = useQueryClient()
  const { hidden } = useInterests()
  const save = useMutation<UserProfileResponse, Error, EntryType[], UserProfileResponse | undefined>({
    mutationKey: MUTATION_KEY,
    // De uno en uno: cada envío lleva la lista entera y el último tiene que ganar.
    scope: { id: 'hidden-types' },
    mutationFn: (types) => updateProfile({ hidden_types: types }),
    onMutate: async (types) => {
      await queryClient.cancelQueries({ queryKey: [PROFILE_QUERY_KEY] })
      const previous = queryClient.getQueryData<UserProfileResponse>([PROFILE_QUERY_KEY])
      if (previous) {
        queryClient.setQueryData<UserProfileResponse>([PROFILE_QUERY_KEY], {
          ...previous,
          hidden_types: types,
        })
      }
      return previous
    },
    onError: (error, _types, previous) => {
      if (previous) queryClient.setQueryData([PROFILE_QUERY_KEY], previous)
      toast({
        variant: 'destructive',
        title: 'No se ha podido guardar qué te interesa',
        description: getSaveErrorMessage(error),
      })
    },
    onSettled: async () => {
      // Si queda otro cambio en cola, pedir el perfil ahora lo desharía en pantalla.
      if (queryClient.isMutating({ mutationKey: MUTATION_KEY }) > 1) return
      await queryClient.invalidateQueries({ queryKey: [PROFILE_QUERY_KEY] })
    },
  })

  return function toggle(type: EntryType): void {
    const next = hidden.includes(type) ? hidden.filter((item) => item !== type) : [...hidden, type]
    if (next.length === ENTRY_TYPES.length) {
      toast({ title: 'Deja al menos uno encendido' })
      return
    }
    save.mutate(next)
  }
}
