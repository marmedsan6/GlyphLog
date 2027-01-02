import { useState } from 'react'
import { useAnimeSeason } from '@/hooks/useDiscover'
import { cn } from '@/lib/utils'
import type { AnimeSeason } from '@/types'
import type { AnimeSeasonResponse, DiscoverAnimeItem, SeasonPeriod } from '@/types/discover'
import { animeToEntry } from '@/utils/discover-entry'
import {
  getNextSeason,
  getSeasonForDate,
  getSeasonStartMonth,
  type SeasonAndYear,
} from '@/utils/discover-format'
import { getGenreLabel } from '@/utils/genre-labels'
import { getSeasonLabel, SEASON_LABELS } from '@/utils/season-labels'
import { animeLibraryRef } from '@/utils/title-match'
import { DiscoverItem } from './discover-item'
import { SeasonFeature } from './season-feature'
import { ExternalLink, SectionError, SectionLoading, SkeletonBlock } from './section-states'

/** AniList deja de contar aquí: con este total, la cifra no es la de la temporada. */
const ANILIST_TOTAL_CAP = 5000

// Temporada de la respuesta, o la calculada en Madrid mientras llega (o si falla),
// para que el selector siempre tenga sus dos rótulos.
function useSeasonLabels(): Record<SeasonPeriod, SeasonAndYear> {
  const { data } = useAnimeSeason('current')
  const current = data ? { season: data.season, year: data.year } : getSeasonForDate(new Date())
  return { current, next: getNextSeason(current.season, current.year) }
}

function lowerSeason(season: AnimeSeason, year?: number): string {
  return getSeasonLabel(season, year).toLowerCase()
}

function anilistSeasonUrl(season: AnimeSeason, year: number): string {
  return `https://anilist.co/search/anime?season=${season.toUpperCase()}&year=${year}`
}

function gridDetail(item: DiscoverAnimeItem): string {
  return item.studio ?? item.genres.slice(0, 2).map(getGenreLabel).join(', ')
}

export function SeasonSection() {
  const [period, setPeriod] = useState<SeasonPeriod>('current')
  const labels = useSeasonLabels()
  const query = useAnimeSeason(period)

  return (
    <section aria-labelledby="home-season-heading" className="pt-[38px]">
      <h1 id="home-season-heading" className="sr-only">
        Temporada de anime
      </h1>
      <div
        role="group"
        aria-label="Temporada"
        className="flex flex-wrap items-baseline gap-x-7 gap-y-2"
      >
        {(['current', 'next'] as const).map((option) => (
          <button
            key={option}
            type="button"
            aria-pressed={period === option}
            onClick={() => setPeriod(option)}
            className={cn(
              'rounded-[3px] font-display text-[38px] font-extrabold leading-none tracking-[-0.02em] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring sm:text-[54px]',
              period === option ? 'text-foreground' : 'text-muted-foreground hover:text-foreground'
            )}
          >
            {getSeasonLabel(labels[option].season, labels[option].year)}
          </button>
        ))}
      </div>

      {query.isPending && <SeasonSkeleton />}
      {query.isError && (
        <div className="mt-6">
          <SectionError what="la temporada" onRetry={() => void query.refetch()} />
        </div>
      )}
      {query.data && <SeasonContent data={query.data} />}
    </section>
  )
}

function SeasonContent({ data }: { data: AnimeSeasonResponse }) {
  const isCurrent = data.period === 'current'
  const [feature, ...rest] = data.items

  if (!feature) {
    return (
      <p className="mt-2.5 text-[15px] text-muted-foreground">
        {isCurrent
          ? `Todavía no hay series para ${lowerSeason(data.season, data.year)}.`
          : `Todavía no hay series anunciadas para ${lowerSeason(data.season, data.year)}.`}
      </p>
    )
  }

  const seasonName = SEASON_LABELS[data.season].toLowerCase()
  const hasCount = data.total < ANILIST_TOTAL_CAP

  return (
    <>
      <p className="mt-2.5 text-[15px] text-muted-foreground">
        {isCurrent
          ? `${hasCount ? `${data.total} series` : 'Series'} en emisión.`
          : `Empieza en ${getSeasonStartMonth(data.season)}. Estas son las series que más gente está esperando.`}
      </p>
      <div className="mt-[26px] grid gap-[34px] md:grid-cols-[300px_1fr]">
        <SeasonFeature key={feature.id} item={feature} />
        <div>
          <ul
            aria-label="Más series de la temporada"
            className="grid grid-cols-2 content-start gap-x-[18px] gap-y-[22px] sm:grid-cols-3 xl:grid-cols-4"
          >
            {rest.slice(0, 8).map((item) => (
              <li key={item.id}>
                <DiscoverItem
                  title={item.title}
                  coverUrl={item.cover_url}
                  coverColor={item.cover_color}
                  score={item.score}
                  detail={gridDetail(item)}
                  entry={animeToEntry(item)}
                  libraryRef={animeLibraryRef(item)}
                  addLabel={isCurrent ? 'Añadir' : 'Añadir a pendientes'}
                />
              </li>
            ))}
          </ul>
          <p className="mt-[22px]">
            <ExternalLink href={anilistSeasonUrl(data.season, data.year)}>
              {isCurrent
                ? `Ver ${hasCount ? `las ${data.total}` : 'todas las'} series de ${seasonName}`
                : `Ver todos los estrenos de ${seasonName}`}
            </ExternalLink>
          </p>
        </div>
      </div>
    </>
  )
}

function SeasonSkeleton() {
  return (
    <SectionLoading label="Cargando la temporada">
      <SkeletonBlock className="mt-3 h-5 w-64" />
      <div className="mt-[26px] grid gap-[34px] md:grid-cols-[300px_1fr]">
        <SkeletonBlock className="aspect-[2/3] max-w-[220px] md:max-w-none" />
        <div className="grid grid-cols-2 content-start gap-x-[18px] gap-y-[22px] sm:grid-cols-3 xl:grid-cols-4">
          {Array.from({ length: 8 }, (_, index) => (
            <SkeletonBlock key={index} className="aspect-[2/3]" />
          ))}
        </div>
      </div>
    </SectionLoading>
  )
}
