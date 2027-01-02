import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { toast } from '@/hooks/use-toast'
import { cn } from '@/lib/utils'
import type { ReportReason } from '@/services/community.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { REPORT_REASON_ORDER, REPORT_REASONS } from '@/utils/report-reasons'

interface ReportFormProps {
  // «este comentario», «esta publicación», «esta respuesta».
  what: string
  send: (reason: ReportReason) => Promise<void>
  onClose: () => void
}

export function ReportForm({ what, send, onClose }: ReportFormProps) {
  const [reason, setReason] = useState<ReportReason | null>(null)
  const report = useMutation({ mutationFn: send })

  function handleSend(): void {
    if (!reason) {
      toast({ title: 'Elige qué pasa' })
      return
    }
    report.mutate(reason, {
      onSuccess: () => {
        toast({ title: 'Denuncia enviada. La revisaremos' })
        onClose()
      },
      onError: (error) =>
        toast({
          variant: 'destructive',
          title: 'No se ha podido enviar la denuncia',
          description: getSaveErrorMessage(error),
        }),
    })
  }

  return (
    <div
      role="group"
      aria-label={`Denunciar ${what}`}
      className="mt-2 rounded-[4px] border border-border bg-card p-4"
    >
      <p className="mb-3 text-sm font-semibold">¿Qué pasa con {what}?</p>
      <div className="grid gap-2 sm:grid-cols-2">
        {REPORT_REASON_ORDER.map((option) => (
          <button
            key={option}
            type="button"
            aria-pressed={reason === option}
            onClick={() => setReason(option)}
            className={cn(
              'min-h-11 rounded-[3px] border px-3 text-[13px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
              reason === option
                ? 'border-foreground bg-foreground text-background'
                : 'border-border bg-card'
            )}
          >
            {REPORT_REASONS[option]}
          </button>
        ))}
      </div>
      <div className="mt-3 flex flex-wrap gap-2">
        <Button type="button" className="h-11" disabled={report.isPending} onClick={handleSend}>
          Enviar denuncia
        </Button>
        <Button type="button" variant="outline" className="h-11" onClick={onClose}>
          Cancelar
        </Button>
      </div>
    </div>
  )
}
