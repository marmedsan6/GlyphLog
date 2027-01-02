import { useState } from 'react'
import { ParticipationGate } from '@/components/shared/community/participation-gate'
import { ErrorState } from '@/components/shared/error-state'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { Button } from '@/components/ui/button'
import type { useComments } from '@/hooks/useComments'
import type { CommentBlocker } from '@/services/community.service'
import type { EntryResponse, EntryType } from '@/types'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { missingProgressText } from '@/utils/comment-progress'
import { CommentForm } from './comment-form'
import { CommentItem } from './comment-item'

interface CommentsTabProps {
  entry: EntryResponse
  query: ReturnType<typeof useComments>
}

export function CommentsTab({ entry, query }: CommentsTabProps) {
  const [isEditing, setIsEditing] = useState(false)
  const { data, isPending, isError, error, refetch } = query

  if (isPending) {
    return (
      <SkeletonScreen label="Cargando los comentarios…" className="space-y-4">
        <Skeleton className="h-[92px]" />
        {Array.from({ length: 3 }, (_, index) => (
          <Skeleton key={index} className="h-[120px]" />
        ))}
      </SkeletonScreen>
    )
  }
  if (isError && !data) {
    return <ErrorState message={getSaveErrorMessage(error)} onRetry={() => void refetch()} />
  }

  const { own, blocker } = data.pages[0]
  // Si alguien comenta mientras se pasa de página, el último de una llega otra vez en la siguiente.
  const comments = [
    ...new Map(data.pages.flatMap((page) => page.comments).map((item) => [item.id, item])).values(),
  ]

  return (
    <div>
      {blocker && <Blocker blocker={blocker} type={entry.type} />}
      {!blocker && !own && <CommentForm entryId={entry.id} />}
      {!blocker && own && isEditing && (
        <CommentForm entryId={entry.id} comment={own} onClose={() => setIsEditing(false)} />
      )}

      <ul aria-label="Comentarios" className="mt-2 divide-y divide-border">
        {own && (!isEditing || blocker) && (
          <CommentItem
            comment={own}
            type={entry.type}
            own={{ entryId: entry.id, canEdit: !blocker, onEdit: () => setIsEditing(true) }}
          />
        )}
        {comments.map((comment) => (
          <CommentItem key={comment.id} comment={comment} type={entry.type} />
        ))}
      </ul>

      {!own && comments.length === 0 && (
        <p className="py-10 text-center text-sm text-muted-foreground">
          Todavía no hay comentarios.
        </p>
      )}
      {query.hasNextPage && (
        <Button
          type="button"
          variant="outline"
          className="mt-2 h-11 w-full"
          disabled={query.isFetchingNextPage}
          onClick={() => void query.fetchNextPage()}
        >
          Ver más comentarios
        </Button>
      )}
    </div>
  )
}

function Blocker({ blocker, type }: { blocker: CommentBlocker; type: EntryType }) {
  if (blocker.reason !== 'progress') return <ParticipationGate reason={blocker.reason} />
  const { title, detail } = missingProgressText(blocker, type)
  return (
    <div className="rounded-[4px] border border-border bg-card p-5">
      <p className="font-semibold">{title}</p>
      {detail && <p className="mt-1 text-sm text-muted-foreground">{detail}</p>}
    </div>
  )
}
