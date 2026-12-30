import { useHomeMe } from '@/hooks/useHome'
import type { WeekPace } from '@/types/home'
import { formatWeekStart, getPaceLabel } from '@/utils/home-format'
import { SectionError, SectionLoading, SkeletonBlock } from './section-states'

// Semanas que llevan rótulo bajo el eje: la primera, la cuarta y la última.
const LABELLED_WEEKS = [0, 3, 7]

// «Tu ritmo» con sesión: episodios marcados cada semana de las últimas 8 (D-15). La
// altura es de episodios; la etiqueta de cada barra suma capítulos y horas.
export function PaceChart({ className }: { className: string }) {
  const query = useHomeMe({ enabled: true })

  return (
    <div className={className}>
      <h3 className="font-display text-lg font-extrabold">Tu ritmo</h3>
      <p className="mb-3.5 mt-0.5 text-[12.5px] text-muted-foreground">
        Episodios que has visto cada semana
      </p>
      {query.isPending && (
        <SectionLoading label="Cargando tu ritmo">
          <SkeletonBlock className="h-[140px]" />
        </SectionLoading>
      )}
      {query.isError && <SectionError what="tu ritmo" onRetry={() => void query.refetch()} />}
      {query.data && <PaceBars weeks={query.data.pace.weeks} />}
    </div>
  )
}

function isEmptyWeek(week: WeekPace): boolean {
  return week.episodes === 0 && week.chapters === 0 && week.hours === 0 && !week.movies
}

function PaceBars({ weeks }: { weeks: WeekPace[] }) {
  if (weeks.every(isEmptyWeek)) {
    return (
      <p className="text-[13px] text-muted-foreground">
        Cuando marques episodios, aquí verás tu ritmo de cada semana.
      </p>
    )
  }

  const max = Math.max(...weeks.map((week) => week.episodes))

  return (
    <>
      <ul
        aria-label="Episodios por semana"
        className="grid h-[140px] grid-cols-8 items-end gap-1.5 border-b border-border"
      >
        {weeks.map((week) => {
          const label = getPaceLabel(week)
          return (
            <li key={week.week_start} className="flex h-full items-end">
              <div
                role="img"
                aria-label={label}
                title={label}
                className="w-full rounded-t-[4px] bg-primary hover:opacity-75"
                style={{ height: barHeight(week, max) }}
              />
            </li>
          )
        })}
      </ul>
      <div
        aria-hidden="true"
        className="mt-1.5 grid grid-cols-8 gap-1.5 text-[11.5px] text-muted-foreground"
      >
        {LABELLED_WEEKS.filter((index) => weeks[index]).map((index) => (
          <span
            key={index}
            className={
              index === weeks.length - 1
                ? 'justify-self-end whitespace-nowrap'
                : 'whitespace-nowrap'
            }
            style={{ gridColumnStart: index + 1 }}
          >
            {formatWeekStart(weeks[index].week_start)}
          </span>
        ))}
      </div>
    </>
  )
}

// La altura sigue los episodios (D-15). Una semana con capítulos u horas pero sin episodios
// lleva una barra mínima para que no parezca vacía.
function barHeight(week: WeekPace, max: number): string {
  if (max > 0 && week.episodes > 0) return `${(week.episodes / max) * 100}%`
  return week.chapters > 0 || week.hours > 0 || week.movies > 0 ? '3px' : '0%'
}
