import { useNavigate, useSearchParams } from 'react-router-dom'
import { ParticipationGate } from '@/components/shared/community/participation-gate'
import { ErrorState } from '@/components/shared/error-state'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { useProfile } from '@/hooks/useProfile'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { parseSection } from '@/utils/forum-sections'
import { getParticipationBlocker } from '@/utils/participation'
import { BackLink } from './back-link'
import { PostForm } from './post-form'

export function NewPostPage() {
  const navigate = useNavigate()
  const [searchParams] = useSearchParams()
  const { data: me, error, refetch } = useProfile({ fresh: true })
  const blocker = me ? getParticipationBlocker(me) : null

  return (
    <div>
      <BackLink />
      <div className="rule-double mb-5">
        <h1 className="font-display text-[26px] font-extrabold leading-tight sm:text-4xl">
          Nueva publicación
        </h1>
      </div>
      {!me && !error && <PostFormSkeleton />}
      {!me && error && (
        <ErrorState message={getSaveErrorMessage(error)} onRetry={() => void refetch()} />
      )}
      {blocker && (
        <div className="max-w-2xl">
          <ParticipationGate reason={blocker} />
        </div>
      )}
      {me && !blocker && (
        <PostForm
          section={parseSection(searchParams.get('section'))}
          cancelTo="/community"
          onSaved={(post) => navigate(`/community/${post.id}`, { replace: true })}
        />
      )}
    </div>
  )
}

export function PostFormSkeleton() {
  return (
    <SkeletonScreen label="Cargando…" className="max-w-2xl space-y-5">
      <Skeleton className="h-[70px]" />
      <Skeleton className="h-[95px]" />
      <Skeleton className="h-[230px]" />
    </SkeletonScreen>
  )
}
