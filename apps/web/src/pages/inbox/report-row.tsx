import { useState } from 'react'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { useResolveReport } from '@/hooks/useInbox'
import { toast } from '@/hooks/use-toast'
import type { InboxReport, ReportAction } from '@/services/feedback.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { relativeDate } from '@/utils/relative-date'
import { REPORT_REASONS } from '@/utils/report-reasons'

const DONE: Record<ReportAction, string> = {
  delete_comment: 'Comentario borrado',
  suspend: 'Cuenta suspendida',
  dismiss: 'Denuncia descartada',
}

export function ReportRow({ report }: { report: InboxReport }) {
  const [isSuspending, setIsSuspending] = useState(false)
  const resolve = useResolveReport(report)
  const author = report.author.username
  const reasons = report.reasons.map((reason) => REPORT_REASONS[reason]).join(' y ')

  function handle(action: ReportAction): void {
    resolve.mutate(action, {
      onSuccess: () => toast({ title: DONE[action] }),
      onError: (error) =>
        toast({
          variant: 'destructive',
          title: 'No se ha podido guardar',
          description: getSaveErrorMessage(error),
        }),
    })
  }

  return (
    <li className="py-3">
      <div className="flex flex-wrap items-center gap-3">
        <div className="mr-auto min-w-0 max-w-full flex-1 basis-64">
          <p className="text-[13px] text-muted-foreground">
            <span className="font-semibold text-foreground">Denuncia</span>,{' '}
            {report.reporters === 1 ? '1 persona' : `${report.reporters} personas`},{' '}
            {relativeDate(report.created_at)}
          </p>
          <p className="break-words text-sm">
            {reasons}, en{' '}
            {report.entry_id ? (
              <Link
                to={`/entries/${report.entry_id}?tab=comentarios`}
                className="font-semibold underline underline-offset-4"
              >
                {report.work_title}
              </Link>
            ) : (
              <span className="font-semibold">{report.work_title}</span>
            )}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {report.comment_exists && (
            <Button
              type="button"
              variant="outline"
              className="h-11"
              disabled={resolve.isPending}
              onClick={() => handle('delete_comment')}
            >
              Borrar comentario
            </Button>
          )}
          <Button
            type="button"
            variant="outline"
            className="h-11"
            aria-expanded={isSuspending}
            disabled={resolve.isPending}
            onClick={() => setIsSuspending(true)}
          >
            Suspender cuenta
          </Button>
          <Button
            type="button"
            variant="outline"
            className="h-11"
            disabled={resolve.isPending}
            onClick={() => handle('dismiss')}
          >
            Descartar
          </Button>
        </div>
      </div>

      {/* Aquí se lee entero, spoilers incluidos: hace falta para decidir. */}
      <div className="mt-3 rounded-[3px] bg-muted p-3 text-sm">
        <p className="font-semibold">{author}</p>
        {report.texts.map((text, index) => (
          <p key={index} className="whitespace-pre-wrap break-words">
            {index > 0 && <span className="text-muted-foreground">Antes de editarlo: </span>}
            {text}
          </p>
        ))}
        {!report.comment_exists && (
          <p className="mt-1 text-[13px] text-muted-foreground">Ya no está publicado.</p>
        )}
      </div>

      {isSuspending && (
        <div
          role="group"
          aria-label={`Suspender a ${author}`}
          className="mt-3 rounded-[4px] border border-border bg-card p-4"
        >
          <p className="text-sm font-semibold">¿Suspender a {author}?</p>
          <p className="mb-3 mt-1 text-sm text-muted-foreground">
            Se borra este comentario y se ocultan los demás. No podrá comentar ni enviar
            solicitudes. Conserva su colección.
          </p>
          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              className="h-11"
              disabled={resolve.isPending}
              onClick={() => handle('suspend')}
            >
              Suspender
            </Button>
            <Button
              type="button"
              variant="outline"
              className="h-11"
              onClick={() => setIsSuspending(false)}
            >
              Cancelar
            </Button>
          </div>
        </div>
      )}
    </li>
  )
}
