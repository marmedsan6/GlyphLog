import { forwardRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { formatAmount, parseRatingInput } from '@/utils/tracking'

interface TrackingRatingProps {
  rating: number | null
  onChange: (rating: number | null) => void
}

const SCORES = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]

// Diez botones para lo habitual y un campo para las notas con decimal.
export const TrackingRating = forwardRef<HTMLDivElement, TrackingRatingProps>(
  function TrackingRating({ rating, onChange }, ref) {
    const [draft, setDraft] = useState<string | null>(null)
    const [error, setError] = useState<string | null>(null)

    function commitDraft(): void {
      if (draft === null) return
      if (draft.trim() === '') {
        setDraft(null)
        setError(null)
        onChange(null)
        return
      }
      const parsed = parseRatingInput(draft)
      if ('error' in parsed) {
        setError(parsed.error)
        return
      }
      setDraft(null)
      setError(null)
      onChange(parsed.value)
    }

    function choose(value: number | null): void {
      setDraft(null)
      setError(null)
      onChange(value)
    }

    return (
      <div ref={ref} tabIndex={-1} className="space-y-2 focus:outline-none">
        <div className="flex min-h-11 items-center gap-2">
          <label htmlFor="rating-value" className="text-[13px] text-muted-foreground">
            Tu nota
          </label>
          <input
            id="rating-value"
            type="text"
            inputMode="decimal"
            placeholder="—"
            value={draft ?? (rating != null ? formatAmount(rating) : '')}
            aria-invalid={!!error}
            aria-describedby={error ? 'rating-error' : undefined}
            onChange={(event) => {
              setDraft(event.target.value)
              setError(null)
            }}
            onFocus={(event) => event.target.select()}
            onBlur={commitDraft}
            onKeyDown={(event) => {
              if (event.key === 'Enter') commitDraft()
              if (event.key === 'Escape') {
                setDraft(null)
                setError(null)
              }
            }}
            className="h-11 w-16 rounded-[3px] border border-input bg-background text-center text-base font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          />
          {rating != null && (
            <Button
              type="button"
              variant="ghost"
              className="ml-auto h-11 text-[13px]"
              onClick={() => choose(null)}
            >
              Quitar nota
            </Button>
          )}
        </div>
        {error && (
          <p id="rating-error" role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <div role="group" aria-label="Puntuar de 1 a 10" className="grid grid-cols-5 gap-1">
          {SCORES.map((score) => (
            <button
              key={score}
              type="button"
              aria-label={`Puntuar con ${score}`}
              aria-pressed={rating === score}
              onClick={() => choose(score)}
              className={cn(
                'h-11 rounded-[3px] text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                rating != null && score <= rating
                  ? 'bg-primary font-semibold text-primary-foreground'
                  : 'bg-muted text-foreground'
              )}
            >
              {score}
            </button>
          ))}
        </div>
      </div>
    )
  }
)
