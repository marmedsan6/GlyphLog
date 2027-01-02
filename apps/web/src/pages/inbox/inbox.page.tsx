import { useEffect, useState } from 'react'
import { ErrorState } from '@/components/shared/error-state'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { Button } from '@/components/ui/button'
import { toast } from '@/hooks/use-toast'
import { useInbox, useInboxScreenshot, useMarkInboxDone } from '@/hooks/useInbox'
import type { InboxItem } from '@/services/feedback.service'
import { getApiErrorMessage, getSaveErrorMessage } from '@/utils/api-errors'
import { describeClient } from '@/utils/describe-client'
import { FEEDBACK_LABELS } from '@/utils/feedback'
import { relativeDate } from '@/utils/relative-date'
import { ForumReportRow, ReportRow } from './report-row'
import { SuspendedAccounts } from './suspended-accounts'

// Quien no administra recibe un 403 de la API y ve su mensaje: aquí no se decide nada.
export function InboxPage() {
  const inbox = useInbox()
  const pending = inbox.data
    ? inbox.data.items.length + inbox.data.reports.length + inbox.data.forum_reports.length
    : 0

  return (
    <>
      <div className="rule-double mb-5">
        <h1 className="font-display text-[26px] font-extrabold leading-tight">Buzón</h1>
        <p className="mt-1 text-sm text-muted-foreground">Solo lo ves tú</p>
      </div>

      {inbox.isPending && (
        <SkeletonScreen label="Cargando el buzón…" className="space-y-3">
          {Array.from({ length: 4 }, (_, index) => (
            <Skeleton key={index} className="h-[68px]" />
          ))}
        </SkeletonScreen>
      )}
      {inbox.isError && (
        <ErrorState
          message={getApiErrorMessage(inbox.error)}
          onRetry={() => void inbox.refetch()}
        />
      )}
      {inbox.data && pending === 0 && (
        <p className="rounded-[4px] border-2 border-dashed border-border py-12 text-center text-sm text-muted-foreground">
          No hay mensajes pendientes.
        </p>
      )}
      {inbox.data && pending > 0 && (
        <ul aria-label="Mensajes" className="divide-y divide-border border-y border-border">
          {/* Antes que los mensajes: lo denunciado sigue a la vista mientras no se decide. */}
          {inbox.data.reports.map((report) => (
            <ReportRow key={report.id} report={report} />
          ))}
          {inbox.data.forum_reports.map((report) => (
            <ForumReportRow key={report.id} report={report} />
          ))}
          {inbox.data.items.map((item) => (
            <InboxRow key={item.id} item={item} />
          ))}
        </ul>
      )}
      {inbox.data && inbox.data.suspended.length > 0 && (
        <SuspendedAccounts accounts={inbox.data.suspended} />
      )}
    </>
  )
}

function InboxRow({ item }: { item: InboxItem }) {
  const [showScreenshot, setShowScreenshot] = useState(false)
  const done = useMarkInboxDone()
  const context = [
    item.page,
    item.user_agent && describeClient(item.user_agent),
    item.app_version && `versión ${item.app_version}`,
  ].filter(Boolean)

  return (
    <li className="py-3">
      <div className="flex flex-wrap items-center gap-3">
        <div className="mr-auto min-w-0 max-w-full flex-1 basis-64">
          <p className="text-[13px] text-muted-foreground">
            <span className="font-semibold text-foreground">{FEEDBACK_LABELS[item.kind]}</span>,{' '}
            {item.username ?? 'sin nombre de usuario'}, {relativeDate(item.created_at)}
          </p>
          <p className="whitespace-pre-wrap break-words text-sm">{item.message}</p>
          {context.length > 0 && (
            <p
              className="break-words text-[13px] text-muted-foreground"
              title={item.user_agent ?? undefined}
            >
              {context.join(', ')}
            </p>
          )}
          {item.email && (
            <a
              // Un correo con «?bcc=» añadiría destinatarios ocultos al borrador.
              href={`mailto:${encodeURIComponent(item.email)}`}
              className="inline-flex min-h-11 items-center break-all text-[13px] font-semibold text-primary underline-offset-4 hover:underline"
            >
              {item.email}
            </a>
          )}
        </div>
        {item.has_screenshot && (
          <Button
            type="button"
            variant="outline"
            className="h-11"
            aria-expanded={showScreenshot}
            onClick={() => setShowScreenshot((current) => !current)}
          >
            {showScreenshot ? 'Ocultar captura' : 'Ver captura'}
          </Button>
        )}
        <Button
          type="button"
          variant="outline"
          className="h-11"
          disabled={done.isPending}
          onClick={() =>
            done.mutate(item.id, {
              onError: (error) =>
                toast({
                  variant: 'destructive',
                  title: 'No se ha podido marcar como hecho',
                  description: getSaveErrorMessage(error),
                }),
            })
          }
        >
          Hecho
        </Button>
      </div>
      {showScreenshot && <Screenshot id={item.id} />}
    </li>
  )
}

function Screenshot({ id }: { id: string }) {
  const { data, isError, refetch } = useInboxScreenshot(id)
  const [url, setUrl] = useState<string | null>(null)

  useEffect(() => {
    if (!data) return
    const objectUrl = URL.createObjectURL(data)
    setUrl(objectUrl)
    return () => URL.revokeObjectURL(objectUrl)
  }, [data])

  if (isError) {
    return (
      <p role="alert" className="mt-3 text-sm text-destructive">
        No se ha podido cargar la captura.{' '}
        <button type="button" className="underline" onClick={() => void refetch()}>
          Reintentar
        </button>
      </p>
    )
  }
  if (!url) return <Skeleton className="mt-3 h-64" />
  return (
    <img
      src={url}
      alt="Captura enviada con el mensaje"
      className="mt-3 max-h-[70vh] max-w-full rounded-[3px] border border-border"
    />
  )
}
