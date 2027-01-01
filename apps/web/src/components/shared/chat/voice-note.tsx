import { Loader2, Square, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { MAX_SECONDS, type VoiceStatus } from '@/hooks/useVoiceNote'
import { cn } from '@/lib/utils'

interface VoiceRecorderProps {
  status: Extract<VoiceStatus, 'starting' | 'recording' | 'transcribing'>
  seconds: number
  onCancel: () => void
  onFinish: () => void
  className?: string
}

const clock = (seconds: number) =>
  `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`

/** Ocupa el sitio del input, con su misma altura, mientras dura la nota de voz. */
export function VoiceRecorder({
  status,
  seconds,
  onCancel,
  onFinish,
  className,
}: VoiceRecorderProps) {
  const recording = status === 'recording'
  return (
    <div className={cn('flex items-center gap-2', className)}>
      <Button
        type="button"
        size="icon"
        variant="outline"
        className="h-11 w-11 shrink-0"
        onClick={onCancel}
        aria-label="Cancelar nota de voz"
      >
        <X className="h-4 w-4" />
      </Button>
      <div className="flex h-11 flex-1 items-center gap-2 px-2 text-sm">
        {recording && (
          <span
            className="h-2.5 w-2.5 rounded-full bg-destructive motion-safe:animate-pulse"
            aria-hidden
          />
        )}
        <span role="status">
          {recording ? 'Grabando' : status === 'starting' ? 'Abriendo…' : 'Transcribiendo…'}
        </span>
        {recording && (
          <span className="ml-auto tabular-nums text-muted-foreground" role="timer">
            {clock(seconds)} / {clock(MAX_SECONDS)}
          </span>
        )}
      </div>
      <Button
        type="button"
        size="icon"
        className="h-11 w-11 shrink-0"
        onClick={onFinish}
        disabled={!recording}
        aria-label="Terminar nota de voz"
      >
        {recording ? (
          <Square className="h-4 w-4 fill-current" />
        ) : (
          <Loader2 className="h-4 w-4 animate-spin" />
        )}
      </Button>
    </div>
  )
}

interface VoiceDownloadDialogProps {
  status: VoiceStatus
  progress: number
  onDownload: () => void
  onRecord: () => void
  onClose: () => void
}

const ACTIONS = { offer: 'Descargar', 'download-failed': 'Reintentar', downloaded: 'Grabar' }

export function VoiceDownloadDialog({
  status,
  progress,
  onDownload,
  onRecord,
  onClose,
}: VoiceDownloadDialogProps) {
  const percent = Math.round(progress * 100)
  const open = status === 'downloading' || status in ACTIONS
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Notas de voz</DialogTitle>
          <DialogDescription>
            Hay que descargar 35 MB una vez. El audio se convierte en texto en tu dispositivo y no se
            guarda.
          </DialogDescription>
        </DialogHeader>
        {status === 'download-failed' && (
          <p role="alert" className="text-sm text-destructive">
            La descarga ha fallado. Comprueba la conexión.
          </p>
        )}
        <DialogFooter>
          {/* Ocupa lo mismo que el botón: el diálogo no salta al empezar ni al terminar. */}
          {status === 'downloading' ? (
            <div className="flex h-11 w-full items-center gap-3 text-sm">
              <div
                role="progressbar"
                aria-label="Descarga"
                aria-valuenow={percent}
                aria-valuemin={0}
                aria-valuemax={100}
                className="h-2 flex-1 overflow-hidden rounded-full bg-muted"
              >
                <div
                  className="h-full bg-primary transition-[width]"
                  style={{ width: `${percent}%` }}
                />
              </div>
              <span className="w-12 text-right tabular-nums text-muted-foreground">{percent} %</span>
            </div>
          ) : (
            <Button
              type="button"
              className="h-11"
              onClick={status === 'downloaded' ? onRecord : onDownload}
            >
              {ACTIONS[status as keyof typeof ACTIONS]}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
