import { useId, useRef, useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Upload, X } from 'lucide-react'
import { useLocation, useSearchParams } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { toast } from '@/hooks/use-toast'
import { cn } from '@/lib/utils'
import { sendFeedback, type FeedbackKind } from '@/services/feedback.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { BUG_PARAM, FEEDBACK_LABELS, readOrigin } from '@/utils/feedback'
import { fitImage } from '@/utils/crop-image'
import { validateImageType } from '@/utils/image-validation'

const KINDS: FeedbackKind[] = ['missing', 'bug', 'other']

const QUESTIONS: Record<FeedbackKind, string> = {
  missing: '¿Qué te gustaría poder hacer?',
  bug: '¿Qué estabas haciendo y qué ha pasado?',
  other: 'Cuéntanos',
}

const MAX_MESSAGE = 2000

export function FeedbackPage() {
  const [searchParams] = useSearchParams()
  const location = useLocation()
  const [kind, setKind] = useState<FeedbackKind>(
    searchParams.get(BUG_PARAM.name) === BUG_PARAM.value ? 'bug' : 'missing'
  )
  const [message, setMessage] = useState('')
  const [contactAllowed, setContactAllowed] = useState(false)
  const [screenshot, setScreenshot] = useState<File | null>(null)
  const [isPreparing, setIsPreparing] = useState(false)
  const fileInput = useRef<HTMLInputElement>(null)
  const messageId = useId()
  const send = useMutation({ mutationFn: sendFeedback })

  async function chooseScreenshot(file: File | null): Promise<void> {
    // Sin vaciarlo, elegir otra vez el mismo archivo no avisaría.
    if (fileInput.current) fileInput.current.value = ''
    if (!file) return
    const problem = validateImageType(file)
    if (problem) {
      toast({ variant: 'destructive', title: problem })
      return
    }
    setIsPreparing(true)
    try {
      setScreenshot(await fitImage(file))
    } catch {
      toast({ variant: 'destructive', title: 'No se ha podido leer la imagen' })
    } finally {
      setIsPreparing(false)
    }
  }

  function handleSubmit(event: React.FormEvent): void {
    event.preventDefault()
    if (!message.trim()) {
      toast({ title: 'Escribe algo antes' })
      return
    }
    send.mutate(
      { kind, message, contactAllowed, page: readOrigin(location.state), screenshot },
      {
        onSuccess: () => {
          setMessage('')
          setScreenshot(null)
        },
        onError: (error) =>
          toast({
            variant: 'destructive',
            title: 'No se ha podido enviar',
            description: getSaveErrorMessage(error),
          }),
      }
    )
  }

  return (
    <>
      <div className="rule-double mb-5">
        <h1 className="font-display text-[26px] font-extrabold leading-tight">
          ¿Echas algo en falta?
        </h1>
      </div>

      {send.isSuccess ? (
        <div
          role="status"
          className="max-w-xl rounded-[4px] border border-border bg-card p-5"
        >
          <p className="font-semibold">Recibido, gracias.</p>
          <p className="mt-1 text-sm text-muted-foreground">
            Lo leemos todo, aunque no siempre podamos responder.
          </p>
          <Button type="button" variant="outline" className="mt-4 h-11" onClick={() => send.reset()}>
            Enviar otra cosa
          </Button>
        </div>
      ) : (
        <form onSubmit={handleSubmit} className="max-w-xl space-y-5">
          <div role="group" aria-label="Qué quieres contarnos" className="grid gap-2 sm:grid-cols-3">
            {KINDS.map((option) => (
              <button
                key={option}
                type="button"
                aria-pressed={kind === option}
                onClick={() => setKind(option)}
                className={cn(
                  'min-h-11 rounded-[3px] border px-3 text-[13px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  kind === option
                    ? 'border-foreground bg-foreground text-background'
                    : 'border-border bg-card'
                )}
              >
                {FEEDBACK_LABELS[option]}
              </button>
            ))}
          </div>

          <div>
            <label htmlFor={messageId} className="mb-1.5 block text-sm font-medium">
              {QUESTIONS[kind]}
            </label>
            <Textarea
              id={messageId}
              value={message}
              onChange={(event) => setMessage(event.target.value)}
              rows={6}
              maxLength={MAX_MESSAGE}
              className="rounded-[3px] text-base md:text-sm"
            />
          </div>

          {kind === 'bug' && (
            <div>
              <input
                ref={fileInput}
                type="file"
                accept="image/jpeg,image/png,image/webp"
                aria-label="Captura de pantalla"
                tabIndex={-1}
                className="sr-only"
                onChange={(event) => void chooseScreenshot(event.target.files?.[0] ?? null)}
              />
              {screenshot ? (
                <div className="flex items-center gap-2 text-sm">
                  <span className="min-w-0 truncate">{screenshot.name}</span>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="h-11 w-11 shrink-0"
                    aria-label="Quitar la captura"
                    onClick={() => setScreenshot(null)}
                  >
                    <X aria-hidden="true" />
                  </Button>
                </div>
              ) : (
                <Button
                  type="button"
                  variant="outline"
                  className="h-11"
                  onClick={() => fileInput.current?.click()}
                >
                  <Upload aria-hidden="true" />
                  Añadir una captura
                </Button>
              )}
              <p className="mt-2 text-[13px] text-muted-foreground">
                Se envía también la página en la que estabas, el navegador y la versión.
              </p>
            </div>
          )}

          <label className="flex min-h-11 items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={contactAllowed}
              onChange={(event) => setContactAllowed(event.target.checked)}
              className="h-4 w-4 accent-primary"
            />
            Podéis escribirme a mi correo si hace falta
          </label>

          <Button type="submit" className="h-11" disabled={send.isPending || isPreparing}>
            {send.isPending ? 'Enviando…' : 'Enviar'}
          </Button>
        </form>
      )}
    </>
  )
}
