import { useState, type FormEvent } from 'react'
import { CommentText } from '@/components/shared/community/comment-text'
import { ParticipationGate } from '@/components/shared/community/participation-gate'
import { ReportForm } from '@/components/shared/community/report-form'
import { SpoilerField } from '@/components/shared/community/spoiler-field'
import { ErrorState } from '@/components/shared/error-state'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { Button } from '@/components/ui/button'
import {
  useCreateForumReply,
  useDeleteForumReply,
  useForumReplies,
  useUpdateForumReply,
} from '@/hooks/useForum'
import { toast } from '@/hooks/use-toast'
import { reportForumReply, type ForumReply } from '@/services/forum.service'
import { getSaveErrorMessage, isRateLimitError } from '@/utils/api-errors'
import type { ParticipationBlocker } from '@/utils/participation'
import { relativeDate } from '@/utils/relative-date'
import { hasContent } from '@/utils/spoiler-text'
import { ContentMenu } from './content-menu'
import { PersonAvatar, PersonName } from './person'

const MAX_LENGTH = 1000

interface RepliesProps {
  postId: string
  blocker: ParticipationBlocker | null
}

export function Replies({ postId, blocker }: RepliesProps) {
  const query = useForumReplies(postId)
  const create = useCreateForumReply(postId)

  // Si alguien borra una mientras se pasa de página, otra puede llegar dos veces.
  const replies = [
    ...new Map(
      query.data?.pages.flatMap((page) => page.replies).map((reply) => [reply.id, reply])
    ).values(),
  ]
  const total = query.data?.pages.at(-1)?.total ?? 0

  return (
    <section className="mt-6" aria-labelledby="replies">
      <h2 id="replies" className="font-display text-lg font-extrabold">
        {!query.data
          ? 'Respuestas'
          : total === 0
            ? 'Sin respuestas todavía'
            : total === 1
              ? '1 respuesta'
              : `${total} respuestas`}
      </h2>

      {query.isPending && (
        <SkeletonScreen label="Cargando las respuestas…" className="space-y-4 py-4">
          {Array.from({ length: 2 }, (_, index) => (
            <Skeleton key={index} className="h-[72px]" />
          ))}
        </SkeletonScreen>
      )}
      {query.isError && !query.data && (
        <div className="mt-3">
          <ErrorState
            message={getSaveErrorMessage(query.error)}
            onRetry={() => void query.refetch()}
          />
        </div>
      )}
      {replies.length > 0 && (
        <ul aria-label="Respuestas" className="divide-y divide-border">
          {replies.map((reply) => (
            <ReplyItem key={reply.id} postId={postId} reply={reply} canEdit={!blocker} />
          ))}
        </ul>
      )}
      {query.hasNextPage && (
        <Button
          type="button"
          variant="outline"
          className="mt-2 h-11 w-full"
          disabled={query.isFetchingNextPage}
          onClick={() => void query.fetchNextPage()}
        >
          Ver más respuestas
        </Button>
      )}

      <div className="mt-4">
        {blocker ? (
          <ParticipationGate reason={blocker} />
        ) : (
          <div className="rounded-[4px] border border-border bg-card p-4 sm:p-5">
            <ReplyForm
              submitLabel="Responder"
              limitMessage="Has llegado al límite de 20 respuestas por hora."
              isSaving={create.isPending}
              save={async (text) => {
                await create.mutateAsync(text)
                // Va al final: si quedan páginas por ver, no se vería salir.
                if (query.hasNextPage) toast({ title: 'Respuesta publicada' })
              }}
            />
          </div>
        )}
      </div>
    </section>
  )
}

interface ReplyItemProps {
  postId: string
  reply: ForumReply
  canEdit: boolean
}

function ReplyItem({ postId, reply, canEdit }: ReplyItemProps) {
  const [isEditing, setIsEditing] = useState(false)
  const [isReporting, setIsReporting] = useState(false)
  const update = useUpdateForumReply(postId, reply.id)
  const remove = useDeleteForumReply(postId, reply.id)

  function handleDelete(close: () => void): void {
    remove.mutate(undefined, {
      onSuccess: () => {
        close()
        toast({ title: 'Respuesta borrada' })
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
    <li className="flex gap-3 py-4">
      <PersonAvatar person={reply.author} className="h-9 w-9" />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <p className="min-w-0 break-words text-[13px] text-muted-foreground">
            <PersonName person={reply.author} />
            {reply.by_post_author && (
              <span className="ml-2 rounded-[2px] bg-secondary px-1.5 py-0.5 text-[11.5px] font-medium text-foreground">
                Autor
              </span>
            )}{' '}
            <span className="whitespace-nowrap">{relativeDate(reply.created_at)}</span>
            {reply.edited_at && ', editado'}
          </p>
          <ContentMenu
            label={`la respuesta de ${reply.author.username}`}
            onReport={() => setIsReporting(true)}
            own={
              reply.own
                ? {
                    onEdit: canEdit ? () => setIsEditing(true) : undefined,
                    deleteTitle: '¿Borrar tu respuesta?',
                    deleteWarning: 'No se puede deshacer.',
                    isDeleting: remove.isPending,
                    onDelete: handleDelete,
                  }
                : undefined
            }
          />
        </div>
        {isEditing && canEdit ? (
          <ReplyForm
            label="Tu respuesta"
            initial={reply.text}
            submitLabel="Guardar"
            limitMessage="Has llegado al límite de 20 cambios por hora."
            isSaving={update.isPending}
            save={async (text) => {
              await update.mutateAsync(text)
              setIsEditing(false)
            }}
            onCancel={() => setIsEditing(false)}
          />
        ) : (
          // Al editarla, un spoiler que estaba abierto vuelve a taparse.
          <CommentText key={reply.text} text={reply.text} />
        )}
        {isReporting && (
          <ReportForm
            what="esta respuesta"
            send={(reason) => reportForumReply(reply.id, reason)}
            onClose={() => setIsReporting(false)}
          />
        )}
      </div>
    </li>
  )
}

interface ReplyFormProps {
  // Sin ella, el formulario lleva su propio título.
  label?: string
  initial?: string
  submitLabel: string
  limitMessage: string
  isSaving: boolean
  save: (text: string) => Promise<void>
  onCancel?: () => void
}

function ReplyForm({
  label,
  initial = '',
  submitLabel,
  limitMessage,
  isSaving,
  save,
  onCancel,
}: ReplyFormProps) {
  const [text, setText] = useState(initial)
  const [error, setError] = useState<string | null>(null)

  async function handleSubmit(event: FormEvent): Promise<void> {
    event.preventDefault()
    setError(null)
    if (!hasContent(text)) {
      toast({ title: 'Escribe algo antes' })
      return
    }
    // Las marcas de un trozo tapado se añaden sin pasar por el límite del campo.
    if (text.trim().length > MAX_LENGTH) {
      toast({ title: `La respuesta no puede pasar de ${MAX_LENGTH} caracteres` })
      return
    }
    try {
      await save(text)
      if (!onCancel) setText('')
    } catch (failure) {
      setError(
        isRateLimitError(failure)
          ? `${limitMessage} Prueba dentro de un rato: lo que has escrito sigue aquí.`
          : getSaveErrorMessage(failure)
      )
    }
  }

  return (
    <form onSubmit={(event) => void handleSubmit(event)}>
      {!label && (
        <label htmlFor="new-reply" className="mb-1.5 block text-sm font-semibold">
          Tu respuesta
        </label>
      )}
      <SpoilerField
        id={label ? undefined : 'new-reply'}
        label={label}
        value={text}
        onChange={setText}
        rows={3}
        maxLength={MAX_LENGTH}
      />
      {error && (
        <p role="alert" className="mt-3 text-sm text-destructive">
          {error}
        </p>
      )}
      <div className="mt-3 flex justify-end gap-2">
        {onCancel && (
          <Button type="button" variant="outline" className="h-11" onClick={onCancel}>
            Cancelar
          </Button>
        )}
        <Button type="submit" className="h-11" disabled={isSaving}>
          {submitLabel}
        </Button>
      </div>
    </form>
  )
}
