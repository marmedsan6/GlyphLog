import { useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { isAxiosError } from 'axios'
import { CommentText } from '@/components/shared/community/comment-text'
import { ReportForm } from '@/components/shared/community/report-form'
import { ErrorState } from '@/components/shared/error-state'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { Button } from '@/components/ui/button'
import { useDeleteForumPost, useForumPost } from '@/hooks/useForum'
import { useProfile } from '@/hooks/useProfile'
import { toast } from '@/hooks/use-toast'
import { reportForumPost, type ForumPost } from '@/services/forum.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { getParticipationBlocker } from '@/utils/participation'
import { relativeDate } from '@/utils/relative-date'
import { BackLink } from './back-link'
import { ContentMenu } from './content-menu'
import { LinkedWork } from './linked-work'
import { PersonAvatar, PersonName } from './person'
import { Replies } from './replies'
import { SectionName } from './section-mark'
import { VoteButton } from './vote-button'

export function PostPage() {
  const { id = '' } = useParams<{ id: string }>()
  const { data: post, isPending, error, refetch } = useForumPost(id)
  const status = isAxiosError(error) ? error.response?.status : undefined
  // 422: una dirección escrita a mano, que no es ni un identificador. También manda sobre lo
  // guardado: si la han borrado, no se sigue enseñando.
  const isGone = status === 404 || status === 422

  return (
    <div className="max-w-3xl">
      <BackLink />
      {isPending && (
        <SkeletonScreen
          label="Cargando la publicación…"
          className="rounded-[4px] border border-border bg-card p-4 sm:p-6"
        >
          <Skeleton className="h-11 w-48" />
          <Skeleton className="mt-4 h-8 w-4/5" />
          <Skeleton className="mt-3 h-24" />
        </SkeletonScreen>
      )}
      {isGone && <PostGone />}
      {error && !isGone && !post && (
        <ErrorState message={getSaveErrorMessage(error)} onRetry={() => void refetch()} />
      )}
      {/* La clave cierra lo que estuviera abierto al pasar de una publicación a otra. */}
      {post && !isGone && <PostView key={post.id} post={post} />}
    </div>
  )
}

export function PostGone() {
  return (
    <div className="rounded-[4px] border-2 border-dashed border-border px-4 py-14 text-center">
      <h1 className="font-display text-xl font-extrabold">Esta publicación ya no está</h1>
      <p className="mb-4 mt-1 text-sm text-muted-foreground">Puede que la hayan borrado.</p>
      <Button asChild variant="outline" className="h-11">
        <Link to="/community">Ver la comunidad</Link>
      </Button>
    </div>
  )
}

function PostView({ post }: { post: ForumPost }) {
  const navigate = useNavigate()
  const { data: me } = useProfile({ fresh: true })
  const remove = useDeleteForumPost(post.id)
  const [isReporting, setIsReporting] = useState(false)
  const blocker = me ? getParticipationBlocker(me) : null

  function handleDelete(): void {
    remove.mutate(undefined, {
      onSuccess: () => {
        toast({ title: 'Publicación borrada' })
        navigate('/community', { replace: true })
      },
      onError: (error) =>
        toast({
          variant: 'destructive',
          title: 'No se ha podido borrar',
          description: getSaveErrorMessage(error),
        }),
    })
  }

  return (
    <>
      <article className="rounded-[4px] border border-border bg-card p-4 sm:p-6">
        <div className="flex items-center gap-3">
          <PersonAvatar person={post.author} className="h-10 w-10" />
          <div className="min-w-0 text-[13px] leading-snug text-muted-foreground">
            <PersonName person={post.author} />
            <p>
              <SectionName section={post.section} />, {relativeDate(post.created_at)}
              {post.edited_at && ', editado'}
            </p>
          </div>
          <ContentMenu
            label="esta publicación"
            onReport={() => setIsReporting(true)}
            own={
              post.own
                ? {
                    onEdit: blocker ? undefined : () => navigate(`/community/${post.id}/edit`),
                    deleteTitle: '¿Borrar tu publicación?',
                    deleteWarning: deleteWarning(post.replies),
                    isDeleting: remove.isPending,
                    onDelete: handleDelete,
                  }
                : undefined
            }
          />
        </div>
        <h1 className="mt-4 break-words font-display text-2xl font-extrabold leading-[1.15] lg:text-[28px]">
          {post.title}
        </h1>
        {post.text && (
          <div className="mt-3">
            <CommentText key={post.text} text={post.text} />
          </div>
        )}
        {post.work && (
          <div className="mt-4">
            <LinkedWork work={post.work} />
          </div>
        )}
        <div className="mt-4">
          <VoteButton post={post} />
        </div>
        {isReporting && (
          <ReportForm
            what="esta publicación"
            send={(reason) => reportForumPost(post.id, reason)}
            onClose={() => setIsReporting(false)}
          />
        )}
      </article>
      <Replies postId={post.id} blocker={blocker} />
    </>
  )
}

function deleteWarning(replies: number): string {
  if (replies === 0) return 'No se puede deshacer.'
  return `Se ${replies === 1 ? 'borra también su respuesta' : `borran también sus ${replies} respuestas`}. No se puede deshacer.`
}
