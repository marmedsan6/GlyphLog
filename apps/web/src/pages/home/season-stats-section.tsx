import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { useAnimeSeason } from '@/hooks/useDiscover'
import type { AnimeSeasonResponse } from '@/types/discover'
import { formatScore } from '@/utils/discover-format'
import { getGenreLabel } from '@/utils/genre-labels'
import { SEASON_LABELS } from '@/utils/season-labels'
import { PaceChart } from './pace-chart'
import { SectionHeader } from './section-header'
import { SectionError, SectionLoading, SkeletonBlock } from './section-states'

interface SeasonStatsSectionProps {
  isAuthenticated: boolean
}

const CHART_CLASS = 'border-t-2 border-foreground pt-3'

// «Géneros» y «Mejor valoradas» salen de la temporada actual; «Tu ritmo» es de
// cada usuario (/home/me) y, sin sesión, invita a crear cuenta.
export function SeasonStatsSection({ isAuthenticated }: SeasonStatsSectionProps) {
  const query = useAnimeSeason('current')

  return (
    <section aria-labelledby="home-stats-heading" className="mt-16">
      <SectionHeader id="home-stats-heading" title="La temporada en cifras" />
      <div className="grid gap-10 md:grid-cols-3">
        {query.isPending && (
          <SectionLoading label="Cargando las cifras de la temporada">
            <SkeletonBlock className="h-56" />
          </SectionLoading>
        )}
        {query.isError && (
          <div className="md:col-span-2">
            <SectionError what="la temporada" onRetry={() => void query.refetch()} />
          </div>
        )}
        {query.data && <SeasonCharts data={query.data} />}
        {isAuthenticated ? <PaceChart className={CHART_CLASS} /> : <PaceInvite />}
      </div>
    </section>
  )
}

interface BarRow {
  label: string
  value: number
  display: string
  hint: string
}

function BarList({ rows, max }: { rows: BarRow[]; max: number }) {
  if (rows.length === 0) {
    return (
      <p className="text-[13px] text-muted-foreground">Todavía no hay datos de esta temporada.</p>
    )
  }
  return (
    <ul>
      {rows.map((row) => (
        <li
          key={row.label}
          title={row.hint}
          className="grid grid-cols-[118px_1fr_32px] items-center gap-2.5 py-[3px] text-[13px] hover:bg-muted"
        >
          <span className="truncate">{row.label}</span>
          <span aria-hidden="true" className="relative h-[9px]">
            <span
              className="absolute inset-y-0 left-0 rounded-r-[4px] bg-primary"
              style={{ width: `${max > 0 ? (row.value / max) * 100 : 0}%` }}
            />
          </span>
          <span className="text-right text-[12.5px] text-muted-foreground">{row.display}</span>
        </li>
      ))}
    </ul>
  )
}

function ChartHeading({ title, subtitle }: { title: string; subtitle: string }) {
  return (
    <>
      <h3 className="font-display text-lg font-extrabold">{title}</h3>
      <p className="mb-3.5 mt-0.5 text-[12.5px] text-muted-foreground">{subtitle}</p>
    </>
  )
}

function SeasonCharts({ data }: { data: AnimeSeasonResponse }) {
  const stats = data.stats
  const sampleSize = stats?.sample_size ?? 0
  const genres = (stats?.genres ?? []).map((genre) => ({
    label: getGenreLabel(genre.name),
    value: genre.count,
    display: String(genre.count),
    hint: `${getGenreLabel(genre.name)}: ${genre.count} de ${sampleSize} series`,
  }))
  const topRated = (stats?.top_rated ?? [])
    .filter((item) => item.score != null)
    .map((item) => ({
      label: item.title,
      value: item.score ?? 0,
      display: formatScore(item.score ?? 0),
      hint: `${item.title}: ${formatScore(item.score ?? 0)}`,
    }))

  return (
    <>
      <div className={CHART_CLASS}>
        <ChartHeading
          title="Géneros"
          subtitle={`Series de cada género entre las ${sampleSize} más populares de ${SEASON_LABELS[data.season].toLowerCase()}`}
        />
        <BarList rows={genres} max={genres[0]?.value ?? 0} />
      </div>
      <div className={CHART_CLASS}>
        <ChartHeading title="Mejor valoradas" subtitle="Nota media en AniList, sobre 10" />
        <BarList rows={topRated} max={10} />
      </div>
    </>
  )
}

function PaceInvite() {
  return (
    <div className={CHART_CLASS}>
      <h3 className="font-display text-lg font-extrabold">Tu ritmo</h3>
      <p className="mb-3.5 mt-0.5 text-[12.5px] text-muted-foreground">
        Con una cuenta, aquí verás cuántos episodios, capítulos y horas de juego llevas cada semana.
      </p>
      <Button asChild variant="outline">
        <Link to="/register">Crear cuenta</Link>
      </Button>
    </div>
  )
}
