import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import type { InboxReport } from '@/services/feedback.service'
import { relativeDate } from '@/utils/relative-date'
import { REPORT_REASONS } from '@/utils/report-reasons'

export type ModerationAction = 'delete' | 'suspend' | 'dismiss'

interface ModerationRowProps {
  report: Pick<InboxReport, 'texts' | 'reasons' | 'reporters' | 'created_at'>
  author: string
  // «en Hunter x Hunter», «en la publicación…».
  place: ReactNode
  deleteLabel: string
  // «este comentario»: lo que se borra al suspender.
  target: string
  exists: boolean
  note?: string | null
  isPending: boolean
  onAction: (action: ModerationAction) => void
}

/** Una denuncia pendiente, sea de un comentario o del foro. */
export function ModerationRow({
  report,
  author,
  place,
  deleteLabel,
  target,
  exists,
  note,
  isPending,
  onAction,
}: ModerationRowProps) {
  const [isSuspending, setIsSuspending] = useState(false)
  const reasons = report.reasons.map((reason) => REPORT_REASONS[reason]).join(' y ')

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
            {reasons}, {place}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {exists && (
            <Button
              type="button"
              variant="outline"
              className="h-11"
              disabled={isPending}
              onClick={() => onAction('delete')}
            >
              {deleteLabel}
            </Button>
          )}
          <Button
            type="button"
            variant="outline"
            className="h-11"
            aria-expanded={isSuspending}
            disabled={isPending}
            onClick={() => setIsSuspending(true)}
          >
            Suspender cuenta
          </Button>
          <Button
            type="button"
            variant="outline"
            className="h-11"
            disabled={isPending}
            onClick={() => onAction('dismiss')}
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
        {(!exists || note) && (
          <p className="mt-1 text-[13px] text-muted-foreground">
            {exists ? note : 'Ya no está publicado.'}
          </p>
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
            Se borra {target} y se oculta lo demás que haya escrito en la comunidad y en las fichas.
            No podrá publicar, responder, votar, comentar ni enviar solicitudes. Conserva su
            colección.
          </p>
          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              className="h-11"
              disabled={isPending}
              onClick={() => onAction('suspend')}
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
