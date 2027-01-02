import { useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { isAxiosError } from 'axios'
import { UserPlus } from 'lucide-react'
import { ParticipationGate } from '@/components/shared/community/participation-gate'
import { PublicActivity } from '@/components/shared/community/public-works'
import { ErrorState } from '@/components/shared/error-state'
import { ProfileAvatar } from '@/components/shared/profile-avatar'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { Button } from '@/components/ui/button'
import {
  useAcceptFriend,
  useBlockPerson,
  usePublicProfile,
  useRemoveFriend,
  useRequestFriend,
} from '@/hooks/useFriends'
import { useProfile } from '@/hooks/useProfile'
import { toast } from '@/hooks/use-toast'
import type { PublicProfile } from '@/services/community.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { getParticipationBlocker } from '@/utils/participation'

export function UserPage() {
  const { username = '' } = useParams<{ username: string }>()
  const { data, isPending, isError, error, refetch } = usePublicProfile(username)

  if (isPending) {
    return (
      <SkeletonScreen label="Cargando el perfil…" className="space-y-7">
        <Skeleton className="h-16 w-64" />
        <Skeleton className="h-40" />
      </SkeletonScreen>
    )
  }
  if (isError) {
    // También responde así si hay un bloqueo por medio: no se distingue a propósito.
    if (isAxiosError(error) && error.response?.status === 404) {
      return (
        <p className="rounded-[4px] border-2 border-dashed border-border py-12 text-center text-sm text-muted-foreground">
          No hay nadie con ese nombre de usuario.
        </p>
      )
    }
    return <ErrorState message={getSaveErrorMessage(error)} onRetry={() => void refetch()} />
  }
  // La clave cierra lo que estuviera abierto al pasar de una persona a otra.
  return <PersonView key={data.username} person={data} />
}

function PersonView({ person }: { person: PublicProfile }) {
  const navigate = useNavigate()
  const { data: me } = useProfile({ fresh: true })
  const [isBlocking, setIsBlocking] = useState(false)
  const block = useBlockPerson()
  const isSelf = person.relation === 'self'
  const blocker = me ? getParticipationBlocker(me) : null
  const canAsk = person.relation === 'none' || person.relation === 'incoming'

  function handleBlock(): void {
    block.mutate(person.username, {
      onSuccess: () => {
        toast({ title: `${person.username} está en personas bloqueadas` })
        navigate('/profile', { replace: true })
      },
    })
  }

  return (
    <div>
      <div className="flex flex-wrap items-center gap-4">
        <span aria-hidden="true">
          <ProfileAvatar
            avatarUrl={person.avatar_url}
            displayName={person.username}
            className="h-16 w-16"
          />
        </span>
        <div className="mr-auto min-w-0">
          <h1 className="break-words font-display text-2xl font-extrabold">{person.username}</h1>
          <p className="text-sm text-muted-foreground">{relationText(person)}</p>
        </div>
        {!isSelf && (
          <div className="flex flex-wrap gap-2">
            {(!blocker || !canAsk) && <FriendButton person={person} />}
            <Button
              type="button"
              variant="outline"
              className="h-11"
              aria-expanded={isBlocking}
              onClick={() => setIsBlocking(true)}
            >
              Bloquear
            </Button>
          </div>
        )}
      </div>

      {isBlocking && (
        <div
          role="group"
          aria-label={`Bloquear a ${person.username}`}
          className="mt-4 rounded-[4px] border border-border bg-card p-4"
        >
          <p className="text-sm font-semibold">¿Bloquear a {person.username}?</p>
          <p className="mb-3 mt-1 text-sm text-muted-foreground">
            {person.relation === 'friends' && 'Dejáis de ser amigos. '}
            Ninguno verá los comentarios ni el perfil del otro. No se le avisa.
          </p>
          <div className="flex flex-wrap gap-2">
            <Button type="button" className="h-11" disabled={block.isPending} onClick={handleBlock}>
              Bloquear
            </Button>
            <Button
              type="button"
              variant="outline"
              className="h-11"
              onClick={() => setIsBlocking(false)}
            >
              Cancelar
            </Button>
          </div>
        </div>
      )}

      {!isSelf && canAsk && blocker && (
        <div className="mt-4">
          <ParticipationGate reason={blocker} />
        </div>
      )}

      <div className="mt-7">
        {person.activity_visible ? (
          <PublicActivity profile={person} />
        ) : (
          <p className="rounded-[4px] border-2 border-dashed border-border px-4 py-12 text-center text-sm text-muted-foreground">
            {person.activity_visibility === 'nobody'
              ? 'No enseña sus favoritas ni lo que está viendo.'
              : 'Cuando seáis amigos verás sus favoritas y lo que está viendo.'}
          </p>
        )}
      </div>
    </div>
  )
}

function relationText(person: PublicProfile): string {
  if (person.relation === 'self') return 'Así te ven los demás'
  if (person.relation === 'friends') return 'Sois amigos'
  if (person.relation === 'incoming') return 'Quiere ser tu amigo'
  if (person.activity_visibility === 'friends') return 'Solo sus amigos ven su actividad'
  return 'No sois amigos'
}

function FriendButton({ person }: { person: PublicProfile }) {
  const request = useRequestFriend()
  const accept = useAcceptFriend()
  const remove = useRemoveFriend()
  const isPending = request.isPending || accept.isPending || remove.isPending

  if (person.relation === 'none' || person.relation === 'incoming') {
    const isIncoming = person.relation === 'incoming'
    return (
      <Button
        type="button"
        className="h-11"
        disabled={isPending}
        onClick={() => (isIncoming ? accept : request).mutate(person.username)}
      >
        <UserPlus aria-hidden="true" />
        {isIncoming ? 'Aceptar solicitud' : 'Añadir como amigo'}
      </Button>
    )
  }
  return (
    <Button
      type="button"
      variant="outline"
      className="h-11"
      disabled={isPending}
      onClick={() => remove.mutate(person.username)}
    >
      {person.relation === 'friends' ? 'Quitar de amigos' : 'Cancelar solicitud'}
    </Button>
  )
}
