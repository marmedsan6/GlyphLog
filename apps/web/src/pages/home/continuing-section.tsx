import { airedCount, episodeLabel } from '@/utils/series-progress'
import { Link } from 'react-router-dom'
import { useHomeMe } from '@/hooks/useHome'
import { cn } from '@/lib/utils'
import type { ContinuingItem } from '@/types/home'
import {
  getContinuingProgress,
  getContinuingSubtitle,
  getNextEpisodeNotice,
} from '@/utils/home-format'
import { DiscoverCover } from './discover-cover'
import { SectionError, SectionLoading, SkeletonBlock } from './section-states'

const GRID_CLASS = 'mt-3.5 grid gap-3.5 sm:grid-cols-2 lg:grid-cols-4'

// «Sigues viendo»: las entradas en curso que devuelve /home/me, ya ordenadas por el
// servidor (primero las que tienen un episodio nuevo sin marcar). Sin ninguna, la
// sección no aparece y solo queda el botón de su cabecera.
export function ContinuingSection({ action }: { action: React.ReactNode }) {
  const query = useHomeMe({ enabled: true })

  const isEmpty = query.data?.continuing.length === 0

  return (
    <section
      aria-labelledby={isEmpty ? undefined : 'home-continuing-heading'}
      className="pt-[30px]"
    >
      {/* El botón no cambia de sitio en el árbol: si al llegar los datos se montara otra vez,
          se cerraría el diálogo que abre. */}
      <div
        className={cn(
          'flex flex-wrap items-center gap-2',
          isEmpty ? 'justify-end' : 'justify-between'
        )}
      >
        {!isEmpty && (
          <h2 id="home-continuing-heading" className="font-display text-[22px] font-extrabold">
            Sigues viendo
          </h2>
        )}
        {action}
      </div>
      {query.isPending && (
        <SectionLoading label="Cargando tus series en curso">
          <div className={GRID_CLASS}>
            {Array.from({ length: 4 }, (_, index) => (
              <SkeletonBlock key={index} className="h-[106px]" />
            ))}
          </div>
        </SectionLoading>
      )}
      {query.isError && (
        <div className="mt-3.5">
          <SectionError what="tus series en curso" onRetry={() => void query.refetch()} />
        </div>
      )}
      {query.data && !isEmpty && (
        <ul aria-label="Series en curso" className={GRID_CLASS}>
          {query.data.continuing.map((item) => (
            <li key={item.entry_id}>
              <ContinuingCard item={item} now={new Date()} />
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

function ContinuingCard({ item, now }: { item: ContinuingItem; now: Date }) {
  const progress = getContinuingProgress(item)
  const aired = airedCount(item.seasons)
  const caughtUp =
    aired != null &&
    (item.current_progress ?? 0) >= aired &&
    (item.next_episode || item.seasons?.some((s) => !s.episodes || s.aired < s.episodes))
  const upcoming = item.available_episode == null ? getNextEpisodeNotice(item, now) : null

  return (
    <Link
      to={`/entries/${item.entry_id}`}
      className="grid h-full grid-cols-[56px_1fr] items-center gap-3 rounded-[4px] border border-border bg-card p-2.5 transition-colors hover:border-primary/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
    >
      <DiscoverCover title={item.title} url={item.cover_image} className="w-14" fromLibrary />
      <div className="min-w-0">
        <p className="line-clamp-2 text-[14px] font-semibold leading-[1.25]">{item.title}</p>
        <p className="text-xs text-muted-foreground">{getContinuingSubtitle(item)}</p>
        {item.type !== 'movie' && <ProgressBar item={item} progress={progress} />}
        <p className="text-xs text-muted-foreground">{progress}</p>
        {caughtUp && <p className="text-xs font-semibold text-success">Al día</p>}
        {item.available_episode != null && (
          <p className="text-xs font-semibold text-primary">
            {episodeLabel(item.available_episode, item.seasons)} disponible
          </p>
        )}
        {upcoming && <p className="text-xs text-muted-foreground">{upcoming}</p>}
      </div>
    </Link>
  )
}

const TRACK_CLASS = 'mb-[5px] mt-[7px] h-1 overflow-hidden rounded-[2px] bg-muted'

// Sin total no hay proporción que enseñar: queda la pista vacía y el texto de al lado
// dice el progreso.
function ProgressBar({ item, progress }: { item: ContinuingItem; progress: string }) {
  const total = item.progress_total
  if (total == null || total <= 0) return <div aria-hidden="true" className={TRACK_CLASS} />

  const current = Math.min(Math.max(item.current_progress ?? 0, 0), total)
  return (
    <div
      role="progressbar"
      aria-label={`Progreso de ${item.title}`}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={current}
      aria-valuetext={progress}
      className={TRACK_CLASS}
    >
      <div className="h-full bg-primary" style={{ width: `${(current / total) * 100}%` }} />
    </div>
  )
}
