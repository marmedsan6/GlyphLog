import { useId } from 'react'
import { ParticipationGate } from '@/components/shared/community/participation-gate'
import { PublicActivity } from '@/components/shared/community/public-works'
import { ErrorState } from '@/components/shared/error-state'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { usePublicProfile } from '@/hooks/useFriends'
import { useUpdateProfile } from '@/hooks/useProfile'
import { toast } from '@/hooks/use-toast'
import type { ActivityVisibility } from '@/services/community.service'
import type { UserProfileResponse } from '@/types'
import { getSaveErrorMessage } from '@/utils/api-errors'

const VISIBILITIES: { value: ActivityVisibility; label: string }[] = [
  { value: 'friends', label: 'Solo mis amigos' },
  { value: 'members', label: 'Cualquiera con cuenta' },
  { value: 'nobody', label: 'Nadie' },
]

export function PublicTab({ profile }: { profile: UserProfileResponse }) {
  const id = useId()
  const update = useUpdateProfile()
  const visibility = (update.isPending && update.variables.activity_visibility) ||
    profile.activity_visibility

  function handleChange(value: string): void {
    const next = VISIBILITIES.find((option) => option.value === value)
    if (!next) return
    update.mutate(
      { activity_visibility: next.value },
      {
        onError: (error) =>
          toast({
            variant: 'destructive',
            title: 'No se ha podido guardar',
            description: getSaveErrorMessage(error),
          }),
      }
    )
  }

  return (
    <div className="max-w-2xl space-y-6">
      <div>
        <label htmlFor={id} className="mb-1.5 block text-sm font-medium">
          Quién ve tus favoritas y lo que estás viendo
        </label>
        <select
          id={id}
          value={visibility}
          disabled={update.isPending}
          onChange={(event) => handleChange(event.target.value)}
          className="h-11 w-full rounded-[3px] border border-border bg-card px-2 text-[13px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {VISIBILITIES.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
        <p className="mt-2 text-sm text-muted-foreground">
          Tu correo y tus notas personales no los ve nadie.
        </p>
      </div>
      {!profile.username ? (
        <ParticipationGate reason="username" />
      ) : (
        visibility !== 'nobody' && <Preview username={profile.username} />
      )}
    </div>
  )
}

function Preview({ username }: { username: string }) {
  const { data, isError, error, refetch } = usePublicProfile(username)
  if (data) return <PublicActivity profile={data} />
  if (isError) {
    return <ErrorState message={getSaveErrorMessage(error)} onRetry={() => void refetch()} />
  }
  return (
    <SkeletonScreen label="Cargando lo que ven los demás…" className="grid grid-cols-5 gap-3">
      {Array.from({ length: 5 }, (_, index) => (
        <Skeleton key={index} className="aspect-[2/3]" />
      ))}
    </SkeletonScreen>
  )
}
