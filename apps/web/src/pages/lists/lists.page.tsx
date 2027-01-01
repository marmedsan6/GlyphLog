import { Link } from 'react-router-dom'
import { Heart, Plus } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ErrorState } from '@/components/shared/error-state'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { useLists } from '@/hooks/useLists'
import type { ListSummary } from '@/services/list.service'
import { countWorks } from '@/utils/list-rules'

const GRID_CLASS = 'grid gap-3 md:grid-cols-2'
const SLOTS = [0, 1, 2, 3]

function ListCard({ list }: { list: ListSummary }) {
  return (
    <Link
      to={`/lists/${list.id}`}
      className="block h-full rounded-[4px] border border-border bg-card p-3 hover:border-foreground/30 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
    >
      {/* Las portadas son decorativas: el enlace ya dice el nombre y cuántas obras hay. */}
      <span aria-hidden="true" className="grid grid-cols-4 gap-1">
        {SLOTS.map((slot) =>
          slot < list.covers.length ? (
            <EntryCover key={slot} coverImage={list.covers[slot]} />
          ) : (
            <span key={slot} className="aspect-[2/3] rounded-[3px] bg-muted" />
          )
        )}
      </span>
      <span className="mt-3 flex items-center gap-2 font-display text-lg font-extrabold leading-tight">
        {list.kind === 'favorites' && (
          <Heart aria-hidden="true" className="h-4 w-4 shrink-0 fill-current text-primary" />
        )}
        <span className="min-w-0 break-words">{list.name}</span>
      </span>
      <span className="text-[13px] text-muted-foreground">
        {countWorks(list.total)}
        {list.kind === 'auto' && ', se rellena sola'}
      </span>
    </Link>
  )
}

function ListCardsSkeleton() {
  return (
    <SkeletonScreen label="Cargando tus listas…" className={GRID_CLASS}>
      {SLOTS.map((card) => (
        <div key={card} className="rounded-[4px] border border-border bg-card p-3">
          <div className="grid grid-cols-4 gap-1">
            {SLOTS.map((slot) => (
              <Skeleton key={slot} className="aspect-[2/3]" />
            ))}
          </div>
          <Skeleton className="mt-3 h-[22px] w-1/2" />
          <Skeleton className="mt-1 h-4 w-1/4" />
        </div>
      ))}
    </SkeletonScreen>
  )
}

export function ListsPage() {
  const { data: lists, isLoading, refetch } = useLists()

  return (
    <div className="space-y-5">
      <div className="rule-double flex flex-wrap items-end justify-between gap-3">
        <h1 className="font-display text-[26px] font-extrabold leading-tight text-foreground sm:text-4xl">
          Mis listas
        </h1>
        <Button asChild variant="ink" className="h-11 shrink-0">
          <Link to="/lists/new">
            <Plus aria-hidden="true" />
            Nueva lista
          </Link>
        </Button>
      </div>

      {lists ? (
        <ul className={GRID_CLASS}>
          {lists.map((list) => (
            <li key={list.id} className="min-w-0">
              <ListCard list={list} />
            </li>
          ))}
        </ul>
      ) : isLoading ? (
        <ListCardsSkeleton />
      ) : (
        <ErrorState
          message="No se pudieron cargar tus listas. Inténtalo de nuevo."
          onRetry={() => void refetch()}
        />
      )}
    </div>
  )
}
