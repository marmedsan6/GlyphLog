import { useLayoutEffect, useRef, useState } from 'react'
import { Mic, Plus, Send, Sparkles, Youtube } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { toast } from '@/hooks/use-toast'
import { useInterests } from '@/hooks/useInterests'
import { useVoiceNote } from '@/hooks/useVoiceNote'
import { cn } from '@/lib/utils'
import type { EntryType } from '@/types'
import { voiceIsSupported } from '@/voice/support'
import { VoiceDownloadDialog, VoiceRecorder } from './voice-note'

interface ChatInputProps {
  value: string
  onChange: (value: string) => void
  onSend: () => void
  /** Función de generación de recomendaciones. Si no se pasa, el botón "+"
   *  no se muestra (p. ej. en el widget flotante, donde las recomendaciones
   *  no están disponibles). */
  onGenerateRecommendations?: (type: EntryType) => void
  /** Abre los canales de YouTube guardados. */
  onOpenYoutube?: () => void
  disabled?: boolean
  placeholder?: string
  className?: string
}

const TYPE_OPTIONS: { value: EntryType; label: string }[] = [
  { value: 'anime', label: 'Anime' },
  { value: 'manga', label: 'Manga' },
  { value: 'game', label: 'Videojuegos' },
  { value: 'series', label: 'Serie' },
  { value: 'movie', label: 'Película' },
]

/**
 * Input del chat: Enter envía, Shift+Enter inserta salto de línea.
 * Incluye un botón "+" que abre un desplegable con funciones:
 * - Recomendaciones (elige tipo).
 * - Descubrimiento YouTube (abre los canales guardados).
 * Con el input vacío, el botón de enviar es el micrófono: la nota de voz se convierte en texto
 * que se puede corregir antes de enviarlo.
 * Deshabilitado mientras GlyphAI está generando.
 */
export function ChatInput({
  value,
  onChange,
  onSend,
  onGenerateRecommendations,
  onOpenYoutube,
  disabled = false,
  placeholder = 'Pregunta a GlyphAI…',
  className,
}: ChatInputProps) {
  const { isOn } = useInterests()
  const [canRecord] = useState(voiceIsSupported)
  const textarea = useRef<HTMLTextAreaElement>(null)
  const voice = useVoiceNote({
    onText: (text) => {
      onChange(text)
      // El campo vuelve a montarse después de este cambio.
      requestAnimationFrame(() => textarea.current?.focus())
    },
    onProblem: (title) => toast({ title, variant: 'destructive' }),
  })

  // Crece con el texto hasta `max-h-32`: lo dictado se tiene que poder leer entero.
  useLayoutEffect(() => {
    const field = textarea.current
    if (!field) return
    field.style.height = 'auto'
    const borders = field.offsetHeight - field.clientHeight
    field.style.height = `${field.scrollHeight + borders}px`
  }, [value, voice.status])

  function handleKeyDown(event: React.KeyboardEvent<HTMLTextAreaElement>): void {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault()
      if (!disabled && value.trim()) {
        onSend()
      }
    }
  }

  const hasFunctions = onGenerateRecommendations || onOpenYoutube

  if (
    voice.status === 'starting' ||
    voice.status === 'recording' ||
    voice.status === 'transcribing'
  ) {
    return (
      <VoiceRecorder
        status={voice.status}
        seconds={voice.seconds}
        onCancel={voice.cancel}
        onFinish={voice.finish}
        className={className}
      />
    )
  }

  return (
    <div className={cn('flex items-end gap-2', className)}>
      {hasFunctions && (
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button
              type="button"
              size="icon"
              variant="outline"
              disabled={disabled}
              className="h-11 w-11 shrink-0"
              aria-label="Abrir funciones"
            >
              <Plus className="h-4 w-4" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" side="top" sideOffset={4}>
            <DropdownMenuLabel>Funciones</DropdownMenuLabel>
            {onGenerateRecommendations && (
              <DropdownMenuSub>
                <DropdownMenuSubTrigger disabled={disabled}>
                  <Sparkles />
                  Recomendaciones
                </DropdownMenuSubTrigger>
                <DropdownMenuSubContent>
                  {TYPE_OPTIONS.filter(({ value: type }) => isOn(type)).map((option) => (
                    <DropdownMenuItem
                      key={option.value}
                      disabled={disabled}
                      onSelect={() => onGenerateRecommendations(option.value)}
                    >
                      {option.label}
                    </DropdownMenuItem>
                  ))}
                </DropdownMenuSubContent>
              </DropdownMenuSub>
            )}
            {onOpenYoutube && (
              <DropdownMenuItem disabled={disabled} onSelect={onOpenYoutube}>
                <Youtube />
                Descubrimiento YouTube
              </DropdownMenuItem>
            )}
          </DropdownMenuContent>
        </DropdownMenu>
      )}

      <VoiceDownloadDialog
        status={voice.status}
        progress={voice.progress}
        onDownload={() => void voice.acceptDownload()}
        onRecord={() => void voice.record()}
        onClose={voice.closeDownload}
      />

      <Textarea
        ref={textarea}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={handleKeyDown}
        placeholder={placeholder}
        disabled={disabled}
        rows={1}
        className="max-h-32 min-h-9 resize-none"
        aria-label="Mensaje para GlyphAI"
      />
      {canRecord && !value.trim() ? (
        <Button
          onClick={() => void voice.start()}
          disabled={disabled}
          size="icon"
          className="h-11 w-11 shrink-0"
          aria-label="Grabar nota de voz"
        >
          <Mic className="h-4 w-4" />
        </Button>
      ) : (
        <Button
          onClick={onSend}
          disabled={disabled || !value.trim()}
          size="icon"
          className="h-11 w-11 shrink-0"
          aria-label="Enviar mensaje"
        >
          <Send className="h-4 w-4" />
        </Button>
      )}
    </div>
  )
}
