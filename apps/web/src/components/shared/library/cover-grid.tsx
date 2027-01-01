import type { ReactNode } from 'react'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { Button } from '@/components/ui/button'
import type { EntryListItem } from '@/types'
import { CoverCard } from './cover-card'
import type { Selection } from './selection'

// Tres por fila en un móvil de 360 px.
export const COVER_GRID_CLASS =
  'grid grid-cols-3 gap-x-2.5 gap-y-4 sm:grid-cols-[repeat(auto-fill,minmax(104px,1fr))] sm:gap-x-3.5'

interface CoverGridProps {
  entries: EntryListItem[]
  // Solo la biblioteca deja elegir varias.
  selection?: Selection
  // Una acción propia debajo de cada obra.
  renderAction?: (entry: EntryListItem) => ReactNode
  hasMore: boolean
  isLoadingMore: boolean
  onLoadMore: () => void
}

export function CoverGrid({
  entries,
  selection,
  renderAction,
  hasMore,
  isLoadingMore,
  onLoadMore,
}: CoverGridProps) {
  return (
    <>
      <ul className={COVER_GRID_CLASS}>
        {entries.map((entry) => (
          <li key={entry.id} className="flex min-w-0 flex-col">
            <div className="flex-1">
              <CoverCard
                entry={entry}
                selecting={selection?.selecting ?? false}
                selected={selection?.isSelected(entry.id) ?? false}
                onToggle={() => selection?.toggle(entry)}
              />
            </div>
            {renderAction?.(entry)}
          </li>
        ))}
      </ul>
      {hasMore && (
        <Button
          type="button"
          variant="outline"
          className="mt-4 h-11 w-full sm:w-auto"
          onClick={onLoadMore}
          disabled={isLoadingMore}
        >
          {isLoadingMore ? 'Cargando…' : 'Ver más'}
        </Button>
      )}
    </>
  )
}

export function CoverGridSkeleton({ items = 6 }: { items?: number }) {
  return (
    <SkeletonScreen label="Cargando entradas…" className={COVER_GRID_CLASS}>
      {Array.from({ length: items }, (_, index) => (
        <Skeleton key={index} className="aspect-[2/3]" />
      ))}
    </SkeletonScreen>
  )
}
