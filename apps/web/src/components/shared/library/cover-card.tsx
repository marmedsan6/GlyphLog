import { Link } from 'react-router-dom'
import { Star } from 'lucide-react'
import { formatAmount, isUpToDate } from '@/utils/tracking'
import type { EntryListItem } from '@/types'
import { EntryCover } from './entry-cover'
import { FavoriteButton } from './favorite-button'
import { Selectable } from './selectable'
import { TypeTag } from './type-tag'

interface CoverCardProps {
  entry: EntryListItem
  selecting: boolean
  selected: boolean
  onToggle: () => void
}

function Content({ entry }: { entry: EntryListItem }) {
  return (
    <span className="flex h-full flex-col gap-1">
      <span className="relative block">
        <EntryCover coverImage={entry.cover_image} className="w-full" />
        {isUpToDate(entry) && (
          <span className="absolute bottom-1 left-1 rounded-[2px] bg-card px-1.5 text-[11px] font-semibold text-success">
            Al día
          </span>
        )}
      </span>
      <span className="line-clamp-2 break-words text-[13px] font-semibold leading-tight">
        {entry.title}
      </span>
      <span className="mt-auto flex flex-wrap items-center justify-between gap-1 text-xs text-muted-foreground">
        <TypeTag type={entry.type} year={entry.year} />
        {entry.rating != null && (
          <span className="inline-flex items-center gap-0.5">
            <Star className="h-3 w-3 fill-current" aria-hidden="true" />
            <span className="sr-only">Tu nota: </span>
            {formatAmount(entry.rating)}
          </span>
        )}
      </span>
    </span>
  )
}

export function CoverCard({ entry, selecting, selected, onToggle }: CoverCardProps) {
  if (selecting) {
    return (
      <Selectable title={entry.title} selected={selected} onToggle={onToggle} className="h-full">
        <Content entry={entry} />
      </Selectable>
    )
  }

  return (
    // El corazón va fuera del enlace: un botón dentro de otro control no se puede usar con teclado.
    <div className="relative h-full">
      <Link
        to={`/entries/${entry.id}`}
        data-testid="entry-card"
        className="block h-full rounded-[4px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2"
      >
        <Content entry={entry} />
      </Link>
      <FavoriteButton entry={entry} variant="cover" />
    </div>
  )
}
