import { useState } from 'react'
import { useReleases } from '@/hooks/useDiscover'
import type { ReleaseType, SeasonPeriod } from '@/types/discover'
import { listingToEntry } from '@/utils/discover-entry'
import { getGenreLabel } from '@/utils/genre-labels'
import { releaseLibraryRef } from '@/utils/title-match'
import { DiscoverItem } from './discover-item'
import { ROW_CLASS } from './row-class'
import { SectionHeader } from './section-header'
import { SectionError, SectionLoading, SkeletonBlock } from './section-states'
import { SectionSwitch, type SwitchOption } from './section-switch'

const PERIOD_OPTIONS: SwitchOption<SeasonPeriod>[] = [
  { value: 'current', label: 'Este mes' },
  { value: 'next', label: 'Mes que viene' },
]

const NAMES: Record<ReleaseType, string> = { series: 'series', movie: 'películas' }

// «Estrenos de series» y «Estrenos de películas»: los mismos datos de Trakt que el chat.
export function ReleasesSection({ type }: { type: ReleaseType }) {
  const [period, setPeriod] = useState<SeasonPeriod>('current')
  const query = useReleases(type, period)
  const headingId = `home-releases-${type}-heading`
  const title = `Estrenos de ${NAMES[type]}`

  return (
    <section aria-labelledby={headingId} className="mt-16">
      <SectionHeader id={headingId} title={title}>
        <SectionSwitch
          label={`Mes de estreno de las ${NAMES[type]}`}
          options={PERIOD_OPTIONS}
          value={period}
          onChange={setPeriod}
        />
      </SectionHeader>

      {query.isPending && (
        <SectionLoading label={`Cargando los estrenos de ${NAMES[type]}`}>
          <div className={ROW_CLASS}>
            {Array.from({ length: 7 }, (_, index) => (
              <SkeletonBlock key={index} className="aspect-[2/3]" />
            ))}
          </div>
        </SectionLoading>
      )}
      {query.isError && (
        <SectionError
          what={`los estrenos de ${NAMES[type]}`}
          onRetry={() => void query.refetch()}
        />
      )}
      {query.data && query.data.items.length === 0 && (
        <p className="text-sm text-muted-foreground">
          No hay estrenos de {NAMES[type]} para {period === 'current' ? 'este mes' : 'el mes que viene'}.
        </p>
      )}
      {query.data && query.data.items.length > 0 && (
        <ul aria-label={title} className={ROW_CLASS}>
          {query.data.items.map((item) => (
            <li key={item.external_id}>
              <DiscoverItem
                title={item.title}
                coverUrl={item.cover_url}
                coverColor={null}
                score={null}
                detail={item.genres.slice(0, 2).map(getGenreLabel).join(', ')}
                entry={listingToEntry(item)}
                libraryRef={releaseLibraryRef(item, type)}
                addLabel="Quiero verla"
              />
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
