import { useRef, useState, type FormEvent } from 'react'
import { ThumbsDown, ThumbsUp } from 'lucide-react'
import { SpoilerField } from '@/components/shared/community/spoiler-field'
import { Button } from '@/components/ui/button'
import { toast } from '@/hooks/use-toast'
import { useSaveComment } from '@/hooks/useComments'
import type { Comment } from '@/services/community.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { hasContent } from '@/utils/spoiler-text'

const MAX_LENGTH = 1000

interface CommentFormProps {
  entryId: string
  // Con comentario, lo edita.
  comment?: Comment
  onClose?: () => void
}

export function CommentForm({ entryId, comment, onClose }: CommentFormProps) {
  const save = useSaveComment(entryId)
  const textRef = useRef<HTMLTextAreaElement>(null)
  const [recommended, setRecommended] = useState<boolean | null>(comment?.recommended ?? null)
  const [text, setText] = useState(comment?.text ?? '')

  function handleSubmit(event: FormEvent): void {
    event.preventDefault()
    if (recommended === null) {
      toast({ title: 'Di si la recomiendas' })
      return
    }
    if (!hasContent(text)) {
      toast({ title: 'Escribe algo antes' })
      textRef.current?.focus()
      return
    }
    // Las marcas de un trozo tapado se añaden sin pasar por el límite del campo.
    if (text.trim().length > MAX_LENGTH) {
      toast({ title: `El comentario no puede pasar de ${MAX_LENGTH} caracteres` })
      return
    }
    save.mutate(
      { recommended, text },
      {
        onSuccess: () => onClose?.(),
        onError: (error) =>
          toast({
            variant: 'destructive',
            title: 'No se ha podido publicar',
            description: getSaveErrorMessage(error),
          }),
      }
    )
  }

  return (
    <form onSubmit={handleSubmit} className="rounded-[4px] border border-border bg-card p-5">
      <div role="group" aria-label="¿La recomiendas?">
        <p className="mb-3 text-sm font-semibold">¿La recomiendas?</p>
        <div className="mb-3 flex gap-2">
          <Button
            type="button"
            variant={recommended === true ? 'secondary' : 'outline'}
            className={recommended === true ? CHOSEN : 'h-11'}
            aria-pressed={recommended === true}
            onClick={() => setRecommended(true)}
          >
            <ThumbsUp aria-hidden="true" />
            Sí
          </Button>
          <Button
            type="button"
            variant={recommended === false ? 'secondary' : 'outline'}
            className={recommended === false ? CHOSEN : 'h-11'}
            aria-pressed={recommended === false}
            onClick={() => setRecommended(false)}
          >
            <ThumbsDown aria-hidden="true" />
            No
          </Button>
        </div>
      </div>

      <SpoilerField
        ref={textRef}
        label="Tu comentario"
        value={text}
        onChange={setText}
        rows={4}
        maxLength={MAX_LENGTH}
        placeholder="Qué te ha parecido"
      />

      <div className="mt-4 flex justify-end gap-2">
        {onClose && (
          <Button type="button" variant="outline" className="h-11" onClick={onClose}>
            Cancelar
          </Button>
        )}
        <Button type="submit" className="h-11" disabled={save.isPending}>
          {comment ? 'Guardar' : 'Publicar'}
        </Button>
      </div>
    </form>
  )
}

const CHOSEN = 'h-11 bg-foreground text-background hover:bg-foreground/90'
