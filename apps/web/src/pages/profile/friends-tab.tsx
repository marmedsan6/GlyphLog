import { useId, useState, type FormEvent, type ReactNode } from 'react'
import { ParticipationGate } from '@/components/shared/community/participation-gate'
import { PersonLink } from '@/components/shared/community/person-link'
import { ErrorState } from '@/components/shared/error-state'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import {
  useAcceptFriend,
  useRemoveFriend,
  useRequestFriend,
  useUnblockPerson,
  type useFriends,
} from '@/hooks/useFriends'
import { toast } from '@/hooks/use-toast'
import type { FriendsOverview } from '@/services/community.service'
import type { EntryType, UserProfileResponse } from '@/types'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { getParticipationBlocker } from '@/utils/participation'

const DOING: Record<EntryType, string> = {
  anime: 'Viendo',
  series: 'Viendo',
  movie: 'Viendo',
  manga: 'Leyendo',
  game: 'Jugando a',
}

interface FriendsTabProps {
  profile: UserProfileResponse
  friends: ReturnType<typeof useFriends>
}

export function FriendsTab({ profile, friends }: FriendsTabProps) {
  const blocker = getParticipationBlocker(profile)
  const { data, isError, error, refetch } = friends

  return (
    <div className="max-w-2xl space-y-6">
      {blocker ? <ParticipationGate reason={blocker} /> : <AddFriend />}
      {data ? (
        <FriendLists data={data} canAccept={!blocker} />
      ) : isError ? (
        <ErrorState message={getSaveErrorMessage(error)} onRetry={() => void refetch()} />
      ) : (
        <SkeletonScreen label="Cargando tus amigos…" className="space-y-3">
          {Array.from({ length: 3 }, (_, index) => (
            <Skeleton key={index} className="h-14" />
          ))}
        </SkeletonScreen>
      )}
    </div>
  )
}

function AddFriend() {
  const id = useId()
  const [username, setUsername] = useState('')
  const request = useRequestFriend()

  function handleSubmit(event: FormEvent): void {
    event.preventDefault()
    const name = username.trim()
    if (!name) {
      toast({ title: 'Escribe un nombre de usuario' })
      return
    }
    request.mutate(name, {
      onSuccess: ({ status }) => {
        setUsername('')
        // Si la otra persona ya te la había enviado, la tuya la acepta.
        toast({
          title: status === 'friends' ? `${name} y tú ya sois amigos` : `Solicitud enviada a ${name}`,
        })
      },
    })
  }

  return (
    <form onSubmit={handleSubmit}>
      <label htmlFor={id} className="mb-1.5 block text-sm font-medium">
        Añadir por nombre de usuario
      </label>
      <div className="flex gap-2">
        <Input
          id={id}
          value={username}
          onChange={(event) => setUsername(event.target.value)}
          maxLength={20}
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder="nombre_de_usuario"
          className="h-11 min-w-0"
        />
        <Button type="submit" className="h-11 shrink-0" disabled={request.isPending}>
          Enviar solicitud
        </Button>
      </div>
    </form>
  )
}

function FriendLists({ data, canAccept }: { data: FriendsOverview; canAccept: boolean }) {
  const accept = useAcceptFriend()
  const remove = useRemoveFriend()
  const unblock = useUnblockPerson()
  const isBusy = accept.isPending || remove.isPending || unblock.isPending

  return (
    <>
      {data.incoming.length > 0 && (
        <PeopleSection title="Quieren ser tus amigos">
          {data.incoming.map((person) => (
            <li key={person.username} className="flex flex-wrap items-center gap-3 py-3">
              <span className="mr-auto w-full min-w-0 sm:w-auto">
                <PersonLink person={person} detail={commonWorks(person.common_works)} />
              </span>
              <span className="flex gap-2">
                {canAccept && (
                  <Button
                    type="button"
                    className="h-11"
                    disabled={isBusy}
                    aria-label={`Aceptar a ${person.username}`}
                    onClick={() => accept.mutate(person.username)}
                  >
                    Aceptar
                  </Button>
                )}
                <Button
                  type="button"
                  variant="outline"
                  className="h-11"
                  disabled={isBusy}
                  aria-label={`Rechazar a ${person.username}`}
                  onClick={() => remove.mutate(person.username)}
                >
                  Rechazar
                </Button>
              </span>
            </li>
          ))}
        </PeopleSection>
      )}

      <PeopleSection title="Tus amigos">
        {data.friends.length === 0 && (
          <li className="py-3 text-sm text-muted-foreground">Todavía no tienes amigos aquí.</li>
        )}
        {data.friends.map((person) => (
          <li key={person.username} className="py-2">
            <PersonLink
              person={person}
              detail={
                person.activity && `${DOING[person.activity.type]} ${person.activity.title}`
              }
            />
          </li>
        ))}
      </PeopleSection>

      {data.outgoing.length > 0 && (
        <PeopleSection title="Solicitudes enviadas">
          {data.outgoing.map((person) => (
            <li key={person.username} className="flex items-center justify-between gap-3 py-2">
              <PersonLink person={person} />
              <Button
                type="button"
                variant="outline"
                className="h-11 shrink-0"
                disabled={isBusy}
                aria-label={`Cancelar la solicitud a ${person.username}`}
                onClick={() => remove.mutate(person.username)}
              >
                Cancelar
              </Button>
            </li>
          ))}
        </PeopleSection>
      )}

      {data.blocked.length > 0 && (
        <PeopleSection title="Personas bloqueadas">
          {data.blocked.map((person) => (
            // Sin enlace: mientras dura el bloqueo su perfil no se puede abrir.
            <li key={person.username} className="flex items-center justify-between gap-3 py-2">
              <span className="min-w-0 truncate text-sm font-semibold">{person.username}</span>
              <Button
                type="button"
                variant="outline"
                className="h-11 shrink-0"
                disabled={isBusy}
                aria-label={`Desbloquear a ${person.username}`}
                onClick={() => unblock.mutate(person.username)}
              >
                Desbloquear
              </Button>
            </li>
          ))}
        </PeopleSection>
      )}
    </>
  )
}

function commonWorks(count: number): string | null {
  if (count === 0) return null
  return count === 1 ? '1 obra en común' : `${count} obras en común`
}

function PeopleSection({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="mb-1 font-display text-lg font-extrabold">{title}</h2>
      <ul className="divide-y divide-border">{children}</ul>
    </section>
  )
}
