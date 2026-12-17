import type { EntryCreate } from '@/types'
import { formatScore } from '@/utils/discover-format'
import { AddToLibraryButton } from './add-to-library-button'
import { DiscoverCover } from './discover-cover'

interface DiscoverItemProps {
  title: string
  coverUrl: string | null
  coverColor: string | null
  score: number | null
  // Texto tras la nota: estudio o géneros.
  detail: string
  entry: EntryCreate
  addLabel: string
}

// Tarjeta de la cuadrícula de temporada y de la fila de manga.
export function DiscoverItem({
  title,
  coverUrl,
  coverColor,
  score,
  detail,
  entry,
  addLabel,
}: DiscoverItemProps) {
  return (
    <div>
      <DiscoverCover title={title} url={coverUrl} color={coverColor} />
      <p className="mt-2 line-clamp-2 text-[13.5px] font-semibold leading-[1.28]">{title}</p>
      <p className="mt-0.5 truncate text-[12.5px] text-muted-foreground">
        {score != null && <b className="font-semibold text-foreground">{formatScore(score)}</b>}
        {score != null && detail && ', '}
        {detail}
      </p>
      <div className="mt-1.5">
        <AddToLibraryButton entry={entry} label={addLabel} />
      </div>
    </div>
  )
}
