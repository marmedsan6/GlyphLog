import { useState } from 'react'
import { ThumbsDown, ThumbsUp } from 'lucide-react'
import { CommentText } from '@/components/shared/community/comment-text'
import { PersonLink } from '@/components/shared/community/person-link'
import { ReportForm } from '@/components/shared/community/report-form'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog'
import { useDeleteComment } from '@/hooks/useComments'
import { toast } from '@/hooks/use-toast'
import { cn } from '@/lib/utils'
import { reportComment, type Comment } from '@/services/community.service'
import type { EntryType } from '@/types'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { reachedLabel } from '@/utils/comment-progress'
import { relativeDate } from '@/utils/relative-date'

const ACTION =
  'min-h-11 rounded-[3px] hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'

interface CommentItemProps {
  comment: Comment
  type: EntryType
  // Solo en el propio, que se edita y se borra en vez de denunciarse.
  own?: { entryId: string; canEdit: boolean; onEdit: () => void }
}

export function CommentItem({ comment, type, own }: CommentItemProps) {
  const [reporting, setReporting] = useState(false)
  const Icon = comment.recommended ? ThumbsUp : ThumbsDown
  const when = relativeDate(comment.created_at) + (comment.edited_at ? ', editado' : '')

  return (
    <li className="py-4">
      <div className="flex items-center justify-between gap-3">
        <PersonLink person={comment.author} detail={`${reachedLabel(comment, type)}, ${when}`} />
        <span
          className={cn(
            'inline-flex shrink-0 items-center gap-1.5 text-[13px] font-semibold',
            comment.recommended ? 'text-success' : 'text-destructive'
          )}
        >
          <Icon aria-hidden="true" className="h-4 w-4" />
          {comment.recommended ? 'Recomendada' : 'No recomendada'}
        </span>
      </div>
      <div className="mt-2">
        {/* Al editarlo, un spoiler que estaba abierto vuelve a taparse. */}
        <CommentText key={comment.text} text={comment.text} />
      </div>
      <div className="mt-1 flex gap-4 text-[13px] text-muted-foreground">
        {own ? (
          <>
            {own.canEdit && (
              <button type="button" className={ACTION} onClick={own.onEdit}>
                Editar
              </button>
            )}
            <DeleteComment entryId={own.entryId} />
          </>
        ) : (
          <button
            type="button"
            className={ACTION}
            aria-expanded={reporting}
            onClick={() => setReporting((current) => !current)}
          >
            Denunciar
          </button>
        )}
      </div>
      {reporting && (
        <ReportForm
          what="este comentario"
          send={(reason) => reportComment(comment.id, reason)}
          onClose={() => setReporting(false)}
        />
      )}
    </li>
  )
}

function DeleteComment({ entryId }: { entryId: string }) {
  const remove = useDeleteComment(entryId)
  const [open, setOpen] = useState(false)

  return (
    <AlertDialog open={open} onOpenChange={setOpen}>
      <AlertDialogTrigger asChild>
        <button type="button" className={ACTION}>
          Borrar
        </button>
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>¿Borrar tu comentario?</AlertDialogTitle>
          <AlertDialogDescription>No se puede deshacer.</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancelar</AlertDialogCancel>
          <AlertDialogAction
            disabled={remove.isPending}
            onClick={(event) => {
              event.preventDefault()
              remove.mutate(undefined, {
                onSuccess: () => setOpen(false),
                onError: (error) =>
                  toast({
                    variant: 'destructive',
                    title: 'No se ha podido borrar',
                    description: getSaveErrorMessage(error),
                  }),
              })
            }}
          >
            Borrar
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
