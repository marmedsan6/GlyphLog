import { Skeleton } from '@/components/shared/skeleton'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { formatShortProgress, getNextStep, isUpToDate } from '@/utils/tracking'
import type { EntryListItem } from '@/types'
import { EntryCover } from './entry-cover'
import { FavoriteButton } from './favorite-button'
import { ProgressBar } from './progress-bar'
import { Selectable } from './selectable'
import { TypeTag } from './type-tag'

interface ContinueCardProps {
  entry: EntryListItem
  selecting: boolean
  selected: boolean
  onToggle: () => void
  onStep: () => void
}

const TITLE_CLASS = 'line-clamp-2 break-words text-sm font-semibold leading-tight'
const CARD_CLASS =
  'grid h-full gap-x-3 gap-y-2 rounded-[4px] border border-border bg-card p-2 sm:p-2.5'

function Details({ entry, title }: { entry: EntryListItem; title: React.ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      {title}
      <span className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1 text-[13px] text-muted-foreground">
        <span>
          {formatShortProgress(entry)}
          {isUpToDate(entry) && <strong className="ml-2 font-semibold text-success">Al día</strong>}
        </span>
        <span className="hidden sm:inline">
          <TypeTag type={entry.type} year={entry.year} />
        </span>
      </span>
      <ProgressBar entry={entry} title={entry.title} />
    </div>
  )
}

// Una entrada en curso con su siguiente paso en un botón. En el móvil el botón va al
// lado; desde `sm`, debajo de los datos.
export function ContinueCard({ entry, selecting, selected, onToggle, onStep }: ContinueCardProps) {
  if (selecting) {
    return (
      <Selectable title={entry.title} selected={selected} onToggle={onToggle} className="h-full">
        <span className={cn(CARD_CLASS, 'grid-cols-[56px_minmax(0,1fr)] pr-9 sm:pr-10')}>
          <EntryCover coverImage={entry.cover_image} className="w-14" />
          <Details entry={entry} title={<span className={TITLE_CLASS}>{entry.title}</span>} />
        </span>
      </Selectable>
    )
  }

  const step = getNextStep(entry)
  const idle = step.kind === 'completed' || step.kind === 'up-to-date'

  return (
    <article
      data-testid="entry-card"
      className={cn(
        CARD_CLASS,
        'grid-cols-[56px_minmax(0,1fr)_72px] items-center sm:grid-cols-[76px_minmax(0,1fr)] sm:grid-rows-[1fr_auto] sm:items-stretch'
      )}
    >
      {/* La portada también abre la ficha; el enlace del título ya la anuncia. */}
      <Link
        to={`/entries/${entry.id}`}
        tabIndex={-1}
        aria-hidden="true"
        className="self-center sm:row-span-2 sm:self-start"
      >
        <EntryCover coverImage={entry.cover_image} className="w-14 sm:w-[76px]" />
      </Link>
      <Details
        entry={entry}
        title={
          <div className="flex items-center justify-between gap-1">
            <h3 className="min-w-0">
              <Link
                to={`/entries/${entry.id}`}
                className="flex min-h-11 items-center rounded-[2px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              >
                <span className={TITLE_CLASS}>{entry.title}</span>
              </Link>
            </h3>
            <FavoriteButton entry={entry} variant="inline" />
          </div>
        }
      />
      <Button
        type="button"
        variant={step.kind === 'advance' ? 'default' : 'outline'}
        aria-label={`${step.label}: ${entry.title}`}
        aria-disabled={idle || undefined}
        onClick={idle ? undefined : onStep}
        className={cn(
          'h-auto min-h-[56px] touch-manipulation whitespace-normal break-words px-1 text-center text-[13px] leading-tight sm:col-start-2 sm:min-h-11 sm:text-sm',
          step.kind === 'complete' && 'text-[11px] sm:text-sm',
          idle && 'cursor-default text-muted-foreground'
        )}
      >
        {step.kind === 'complete' ? (
          <>
            <span className="sm:hidden">Completar</span>
            <span className="hidden sm:inline">{step.label}</span>
          </>
        ) : (
          step.label
        )}
      </Button>
    </article>
  )
}

// Mismo hueco y mismo alto que la tarjeta real: al llegar los datos no salta la lista.
export function ContinueCardSkeleton() {
  return (
    <div
      aria-hidden="true"
      className={cn(
        CARD_CLASS,
        'grid-cols-[56px_minmax(0,1fr)_72px] items-center sm:grid-cols-[76px_minmax(0,1fr)] sm:grid-rows-[1fr_auto] sm:items-stretch'
      )}
    >
      <Skeleton className="aspect-[2/3] w-14 self-center sm:row-span-2 sm:w-[76px] sm:self-start" />
      <div className="flex min-w-0 flex-col gap-1.5">
        <Skeleton className="h-4 w-3/4" />
        <Skeleton className="h-3 w-1/2" />
        <Skeleton className="h-2 w-full" />
      </div>
      <Skeleton className="h-full min-h-[56px] sm:col-start-2 sm:min-h-11" />
    </div>
  )
}
