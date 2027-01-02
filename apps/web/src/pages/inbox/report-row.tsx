import { Link } from 'react-router-dom'
import { useResolveForumReport, useResolveReport } from '@/hooks/useInbox'
import { toast } from '@/hooks/use-toast'
import type { ForumInboxReport, InboxReport } from '@/services/feedback.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { ModerationRow, type ModerationAction } from './moderation-row'

const LINK = 'font-semibold underline underline-offset-4'

function announce(deleted: string, action: ModerationAction) {
  const done = { delete: deleted, suspend: 'Cuenta suspendida', dismiss: 'Denuncia descartada' }
  return {
    onSuccess: () => toast({ title: done[action] }),
    onError: (error: Error) =>
      toast({
        variant: 'destructive' as const,
        title: 'No se ha podido guardar',
        description: getSaveErrorMessage(error),
      }),
  }
}

export function ReportRow({ report }: { report: InboxReport }) {
  const resolve = useResolveReport(report)

  return (
    <ModerationRow
      report={report}
      author={report.author.username}
      place={
        <>
          en{' '}
          {report.entry_id ? (
            <Link to={`/entries/${report.entry_id}?tab=comentarios`} className={LINK}>
              {report.work_title}
            </Link>
          ) : (
            <span className="font-semibold">{report.work_title}</span>
          )}
        </>
      }
      deleteLabel="Borrar comentario"
      target="este comentario"
      exists={report.comment_exists}
      isPending={resolve.isPending}
      onAction={(action) =>
        resolve.mutate(
          action === 'delete' ? 'delete_comment' : action,
          announce('Comentario borrado', action)
        )
      }
    />
  )
}

export function ForumReportRow({ report }: { report: ForumInboxReport }) {
  const resolve = useResolveForumReport(report)
  const isPost = report.kind === 'post'
  const replies = report.replies === 1 ? '1 respuesta' : `${report.replies} respuestas`

  return (
    <ModerationRow
      report={report}
      author={report.author.username}
      place={
        <>
          en {isPost ? 'la publicación' : 'una respuesta en'}{' '}
          {report.post_exists ? (
            <Link to={`/community/${report.post_id}`} className={LINK}>
              {report.post_title}
            </Link>
          ) : (
            <span className="font-semibold">{report.post_title}</span>
          )}
        </>
      }
      deleteLabel={isPost ? 'Borrar publicación' : 'Borrar respuesta'}
      target={isPost ? 'esta publicación' : 'esta respuesta'}
      exists={report.exists}
      note={
        isPost && report.replies > 0
          ? `Tiene ${replies}. Al borrarla se ${report.replies === 1 ? 'borra' : 'borran'} también.`
          : null
      }
      isPending={resolve.isPending}
      onAction={(action) =>
        resolve.mutate(
          action,
          announce(isPost ? 'Publicación borrada' : 'Respuesta borrada', action)
        )
      }
    />
  )
}
