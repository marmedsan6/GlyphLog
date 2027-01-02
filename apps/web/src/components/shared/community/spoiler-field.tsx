import { forwardRef, useId, useImperativeHandle, useRef } from 'react'
import { EyeOff } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { toast } from '@/hooks/use-toast'
import { SPOILER_MARK, splitSpoilers, toggleSpoiler } from '@/utils/spoiler-text'
import { CommentText } from './comment-text'

interface SpoilerFieldProps {
  id?: string
  // Solo si no hay una etiqueta escrita al lado.
  label?: string
  value: string
  onChange: (value: string) => void
  rows: number
  maxLength: number
  placeholder?: string
}

/** Texto en el que se puede tapar un trozo, con la vista de cómo lo leerán los demás. */
export const SpoilerField = forwardRef<HTMLTextAreaElement, SpoilerFieldProps>(
  function SpoilerField({ id, label, value, onChange, rows, maxLength, placeholder }, ref) {
    const textRef = useRef<HTMLTextAreaElement>(null)
    useImperativeHandle(ref, () => textRef.current!)
    const hintId = useId()
    const hasSpoiler = splitSpoilers(value).some((part) => part.hidden)

    function handleSpoiler(): void {
      const field = textRef.current
      if (!field) return
      const next = toggleSpoiler({
        text: value,
        start: field.selectionStart,
        end: field.selectionEnd,
      })
      field.focus()
      if (!next) {
        toast({ title: 'Selecciona antes el trozo que quieres tapar' })
        return
      }
      onChange(next.text)
      // La selección se recoloca cuando React ya ha escrito el texto nuevo.
      requestAnimationFrame(() => field.setSelectionRange(next.start, next.end))
    }

    return (
      <div>
        <Textarea
          id={id}
          ref={textRef}
          value={value}
          onChange={(event) => onChange(event.target.value)}
          aria-label={label}
          aria-describedby={hintId}
          rows={rows}
          maxLength={maxLength}
          placeholder={placeholder}
          className="rounded-[3px] text-base md:text-sm"
        />
        <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1">
          <Button
            type="button"
            variant="outline"
            className="h-11"
            // Sin quitarle el foco al texto: en el móvil se cerraría el teclado.
            onMouseDown={(event) => event.preventDefault()}
            onClick={handleSpoiler}
          >
            <EyeOff aria-hidden="true" />
            Tapar spoiler
          </Button>
          <p id={hintId} className="text-[13px] text-muted-foreground">
            Selecciona el trozo y tápalo. Queda entre {SPOILER_MARK}.
          </p>
        </div>
        {hasSpoiler && (
          <div className="mt-3">
            <p className="mb-1 text-[13px] text-muted-foreground">Así lo verán los demás:</p>
            <CommentText text={value.trim()} />
          </div>
        )}
      </div>
    )
  }
)
