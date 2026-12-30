import { useState } from 'react'
import { Minus, Plus } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ProgressBar } from '@/components/shared/library/progress-bar'
import type { EntrySaver } from '@/lib/entry-saver'
import {
  formatAmount,
  formatShortProgress,
  getNextStep,
  getPreviousValue,
  getProgressUnit,
  isUpToDate,
  parseProgressInput,
} from '@/utils/tracking'
import type { EntryResponse } from '@/types'

interface TrackingProgressProps {
  entry: EntryResponse
  saver: EntrySaver
  onRate: () => void
}

const UNIT_NAMES = { episodes: 'ep.', chapters: 'cap.', hours: 'h' } as Record<string, string>
const STEP_BUTTON_CLASS = 'h-11 w-11 shrink-0 touch-manipulation'

export function TrackingProgress({ entry, saver, onRate }: TrackingProgressProps) {
  const [draft, setDraft] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)

  const current = entry.current_progress ?? 0
  const total = entry.progress_total
  const canAdd = getNextStep({ ...entry, status: 'watching' }).kind === 'advance'

  function save(value: number): void {
    saver.change(entry, { current_progress: value }, { onRate })
  }

  // Se calcula con lo pendiente incluido: varios toques seguidos se acumulan.
  function handleStep(direction: 1 | -1): void {
    setDraft(null)
    setError(null)
    const latest = saver.view(entry)
    if (direction === -1) {
      save(getPreviousValue(latest))
      return
    }
    const next = getNextStep({ ...latest, status: 'watching' })
    if (next.kind === 'advance') save(next.value)
  }

  function commitDraft(): void {
    if (draft === null) return
    const parsed = parseProgressInput(draft, entry)
    if ('error' in parsed) {
      setError(parsed.error)
      return
    }
    setDraft(null)
    setError(null)
    save(parsed.value)
  }

  return (
    <div className="space-y-2">
      <label htmlFor="progress-current" className="block text-[13px] text-muted-foreground">
        Progreso{entry.type === 'series' && ' · ' + formatShortProgress(entry)}
      </label>
      <div className="flex items-center gap-2">
        <Button
          type="button"
          variant="outline"
          size="icon"
          className={STEP_BUTTON_CLASS}
          aria-label="Restar progreso"
          aria-disabled={current <= 0 || undefined}
          onClick={() => handleStep(-1)}
        >
          <Minus aria-hidden="true" />
        </Button>
        <div className="flex min-w-0 flex-1 items-center justify-center gap-1.5">
          <input
            id="progress-current"
            type="text"
            inputMode={entry.type === 'game' ? 'decimal' : 'numeric'}
            value={draft ?? formatAmount(current)}
            aria-invalid={!!error}
            aria-describedby={error ? 'progress-error' : undefined}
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
            className="h-11 w-20 rounded-[3px] border border-input bg-background text-center text-base font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          />
          <span className="text-sm text-muted-foreground">
            {total ? `/ ${formatAmount(total)} ` : ''}
            {UNIT_NAMES[getProgressUnit(entry)]}
          </span>
        </div>
        <Button
          type="button"
          variant="outline"
          size="icon"
          className={STEP_BUTTON_CLASS}
          aria-label="Sumar progreso"
          aria-disabled={!canAdd || undefined}
          disabled={entry.type === 'series' && !canAdd}
          onClick={() => handleStep(1)}
        >
          <Plus aria-hidden="true" />
        </Button>
      </div>
      {error && (
        <p id="progress-error" role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      <ProgressBar entry={entry} title={entry.title} />
      {isUpToDate(entry) && <p className="text-sm font-semibold text-success">Al día</p>}
    </div>
  )
}

// «Visto el 18»: el siguiente paso, con lo pendiente de guardar incluido.
export function NextStepButton({ entry, saver, onRate }: TrackingProgressProps) {
  if (entry.type === 'movie') {
    const seen = entry.status === 'completed'
    return (
      <Button
        type="button"
        className="h-12 w-full"
        variant={seen ? 'outline' : 'default'}
        onClick={() =>
          saver.change(entry, { status: seen ? 'plan_to_watch' : 'completed' }, { onRate })
        }
      >
        {seen ? 'Marcar como no vista' : 'Marcar como vista'}
      </Button>
    )
  }
  const step = getNextStep(entry)
  if (step.kind !== 'advance' && step.kind !== 'complete') return null

  function handleNext(): void {
    const next = getNextStep(saver.view(entry))
    if (next.kind === 'advance') {
      saver.change(entry, { current_progress: next.value }, { onRate })
    } else if (next.kind === 'complete') {
      saver.change(entry, { status: 'completed' }, { onRate })
    }
  }

  return (
    <Button
      type="button"
      variant={step.kind === 'advance' ? 'default' : 'outline'}
      className="h-12 w-full touch-manipulation"
      onClick={handleNext}
    >
      {step.label}
    </Button>
  )
}
