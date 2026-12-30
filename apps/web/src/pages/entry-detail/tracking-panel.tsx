import { useEffect, useRef, type ReactNode } from 'react'
import { useLocation } from 'react-router-dom'
import { cn } from '@/lib/utils'
import type { EntrySaver } from '@/lib/entry-saver'
import { getStatusLabel } from '@/utils/entry-labels'
import { statusesFor } from '@/utils/library-params'
import type { EntryResponse } from '@/types'
import { TrackingNotes } from './tracking-notes'
import { NextStepButton, TrackingProgress } from './tracking-progress'
import { TrackingRating } from './tracking-rating'

interface TrackingPanelProps {
  entry: EntryResponse
  saver: EntrySaver
  onRate: () => void
  // En el móvil el siguiente episodio ya está fuera, encima de las pestañas.
  showNext: boolean
  offer: ReactNode
}

// Tu seguimiento: todo se cambia en el sitio y se guarda solo.
export function TrackingPanel({ entry, saver, onRate, showNext, offer }: TrackingPanelProps) {
  const location = useLocation()
  const ratingRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (location.hash !== '#nota') return
    ratingRef.current?.focus({ preventScroll: true })
    ratingRef.current?.scrollIntoView?.({ block: 'center' })
  }, [location.hash, location.key])

  return (
    <section
      aria-label="Tu seguimiento"
      className="flex flex-col gap-4 rounded-[4px] border border-border bg-card p-3.5"
    >
      <div>
        <p id="status-label" className="mb-2 text-[13px] text-muted-foreground">
          Estado
        </p>
        <div role="group" aria-labelledby="status-label" className="flex flex-wrap gap-1.5">
          {statusesFor(entry.type).map((status) => (
            <button
              key={status}
              type="button"
              aria-pressed={entry.status === status}
              onClick={() => saver.change(entry, { status }, { onRate })}
              className={cn(
                'min-h-11 rounded-[3px] border px-2.5 text-[13px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                entry.status === status
                  ? 'border-foreground bg-foreground text-background'
                  : 'border-border bg-background'
              )}
            >
              {getStatusLabel(entry.type, status)}
            </button>
          ))}
        </div>
      </div>
      <div className="order-first space-y-2 md:order-none">
        {entry.type !== 'movie' && <TrackingProgress entry={entry} saver={saver} onRate={onRate} />}
        {showNext && <NextStepButton entry={entry} saver={saver} onRate={onRate} />}
        {offer}
      </div>
      <TrackingRating
        ref={ratingRef}
        rating={entry.rating}
        onChange={(rating) => saver.change(entry, { rating })}
      />
      <TrackingNotes entry={entry} saver={saver} />
    </section>
  )
}
