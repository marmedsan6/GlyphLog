import type { DiscoverAnimeItem } from '@/types/discover'
import { animeToEntry } from '@/utils/discover-entry'
import { formatScore } from '@/utils/discover-format'
import { getGenreLabel } from '@/utils/genre-labels'
import { animeLibraryRef } from '@/utils/title-match'
import { AddToLibraryButton } from './add-to-library-button'
import { DiscoverCover } from './discover-cover'
import { useIsInLibrary } from './home-library-context'

const TO_BE_ANNOUNCED = 'Por anunciar'

function episodesFact(item: DiscoverAnimeItem): string {
  if (item.episodes != null) return String(item.episodes)
  return item.status === 'RELEASING' ? 'En emisión' : TO_BE_ANNOUNCED
}

// La serie más popular de la temporada, con sus datos.
export function SeasonFeature({ item }: { item: DiscoverAnimeItem }) {
  const inLibrary = useIsInLibrary(animeLibraryRef(item))
  const facts: [string, string][] = [
    ['Nota', item.score != null ? `${formatScore(item.score)} de 10` : TO_BE_ANNOUNCED],
    ['Estudio', item.studio ?? TO_BE_ANNOUNCED],
    ['Episodios', episodesFact(item)],
    ['Géneros', item.genres.map(getGenreLabel).join(', ') || TO_BE_ANNOUNCED],
  ]

  return (
    <div>
      <DiscoverCover
        title={item.title}
        url={item.cover_url}
        color={item.cover_color}
        ribbon={inLibrary ? 'normal' : undefined}
        className="max-w-[220px] rounded-[4px] shadow-[0_18px_40px_-22px_oklch(var(--shadow-ink)/0.55)] md:max-w-none"
      />
      <h3 className="mt-4 font-display text-[26px] font-extrabold leading-[1.12]">{item.title}</h3>
      <dl className="mt-3 grid grid-cols-[auto_1fr] gap-x-3.5 gap-y-[3px] text-[13.5px]">
        {facts.map(([term, value]) => (
          <div key={term} className="contents">
            <dt className="text-muted-foreground">{term}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      <div className="mt-4">
        <AddToLibraryButton
          entry={animeToEntry(item)}
          label="Añadir a pendientes"
          appearance="button"
          inLibrary={inLibrary}
        />
      </div>
    </div>
  )
}
