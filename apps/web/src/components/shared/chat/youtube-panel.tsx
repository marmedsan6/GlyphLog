import { useEffect, useId, useRef, useState } from 'react'
import { X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { toast } from '@/hooks/use-toast'
import { useYoutubeChannels } from '@/hooks/useYoutubeChannels'

// Las direcciones que entiende la API: @nombre, /channel/, /c/ y /user/.
const CHANNEL_URL = /youtube\.com\/(@|channel\/|c\/|user\/)[\p{L}\p{N}_.%-]/iu

function shortUrl(url: string): string {
  return url.replace(/^https?:\/\/(www\.)?/i, '')
}

interface YoutubePanelProps {
  onAnalyze: (channelUrls: string[]) => void
  onClose: () => void
  disabled: boolean
}

/** Canales guardados y botón de analizar, encima del campo del chat. */
export function YoutubePanel({ onAnalyze, onClose, disabled }: YoutubePanelProps) {
  const { channels, addChannel, removeChannel, canAddMore, maxChannels } = useYoutubeChannels()
  const [url, setUrl] = useState('')
  const titleId = useId()
  const title = useRef<HTMLHeadingElement>(null)

  // Se abre desde un menú que se cierra: sin esto el foco se perdería.
  useEffect(() => title.current?.focus(), [])

  function handleAdd(event: React.FormEvent): void {
    event.preventDefault()
    const channel = url.trim()
    if (!CHANNEL_URL.test(channel)) {
      toast({ title: 'Pega la dirección de un canal de YouTube' })
      return
    }
    try {
      addChannel(channel)
      setUrl('')
    } catch (error) {
      toast({ title: error instanceof Error ? error.message : 'No se ha podido añadir' })
    }
  }

  return (
    <section
      aria-labelledby={titleId}
      onKeyDown={(event) => event.key === 'Escape' && onClose()}
      className="max-h-[60%] shrink-0 overflow-y-auto border-t border-border bg-background p-4"
    >
      <div className="flex items-center justify-between">
        <h2
          id={titleId}
          ref={title}
          tabIndex={-1}
          className="font-display text-lg font-extrabold focus:outline-none"
        >
          Descubrimiento YouTube
        </h2>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          className="h-11 w-11"
          aria-label="Cerrar"
          onClick={onClose}
        >
          <X aria-hidden="true" />
        </Button>
      </div>

      {channels.length > 0 && (
        <ul aria-label="Canales guardados" className="mt-1">
          {channels.map((channel) => (
            <li
              key={channel}
              className="flex items-center justify-between gap-2 border-b border-border text-sm"
            >
              <span className="truncate">{shortUrl(channel)}</span>
              <Button
                type="button"
                variant="ghost"
                size="icon"
                className="h-11 w-11 shrink-0 text-muted-foreground"
                aria-label={`Quitar ${shortUrl(channel)}`}
                onClick={() => removeChannel(channel)}
              >
                <X aria-hidden="true" />
              </Button>
            </li>
          ))}
        </ul>
      )}

      {canAddMore && (
        <form onSubmit={handleAdd} className="mt-3 flex gap-2">
          <Input
            value={url}
            onChange={(event) => setUrl(event.target.value)}
            inputMode="url"
            autoComplete="off"
            placeholder="https://www.youtube.com/@canal"
            aria-label="Dirección del canal"
            className="h-11"
          />
          <Button type="submit" variant="outline" className="h-11">
            Añadir
          </Button>
        </form>
      )}

      <div className="mt-3 flex items-center justify-between gap-3">
        <p className="text-[13px] text-muted-foreground">
          {channels.length} de {maxChannels} canales. Se quedan guardados.
        </p>
        <Button
          type="button"
          className="h-11"
          disabled={disabled || channels.length === 0}
          onClick={() => onAnalyze(channels)}
        >
          Analizar
        </Button>
      </div>
    </section>
  )
}
