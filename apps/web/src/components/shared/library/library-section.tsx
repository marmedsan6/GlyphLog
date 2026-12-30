import { useId } from 'react'
import { ChevronDown } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { useSectionEntries } from '@/hooks/useEntries'
import { useEntrySaver } from '@/hooks/useEntrySaver'
import { cn } from '@/lib/utils'
import { sectionLabel, type LibraryParams } from '@/utils/library-params'
import type { EntryStatus } from '@/types'
import { CoverGrid, CoverGridSkeleton } from './cover-grid'
import type { Selection } from './selection'

// Divisible por 3, que es lo que cabe en una fila del móvil.
export const SECTION_PAGE_SIZE = 30

interface LibrarySectionProps {
  status: EntryStatus
  count: number
  filters: LibraryParams
  collapsed: boolean
  onToggle: () => void
  selection: Selection
}

export function LibrarySection({
  status,
  count,
  filters,
  collapsed,
  onToggle,
  selection,
}: LibrarySectionProps) {
  const headingId = useId()
  const contentId = useId()
  const saver = useEntrySaver()
  const section = useSectionEntries({
    status,
    filters,
    pageSize: SECTION_PAGE_SIZE,
    enabled: !collapsed,
  })

  return (
    <section aria-labelledby={headingId}>
      <h2 id={headingId} className="border-b border-border">
        <button
          type="button"
          aria-expanded={!collapsed}
          aria-controls={contentId}
          onClick={onToggle}
          className="flex min-h-11 w-full items-center gap-2 rounded-[2px] text-left font-display text-lg font-extrabold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <ChevronDown
            aria-hidden="true"
            className={cn('h-4 w-4 transition-transform', collapsed && '-rotate-90')}
          />
          {sectionLabel(filters.type, status)}
          <span className="font-sans text-sm font-normal text-muted-foreground">{count}</span>
        </button>
      </h2>
      <div id={contentId} hidden={collapsed} className="pt-3">
        {collapsed ? null : section.isLoading ? (
          <CoverGridSkeleton items={Math.min(count, 6)} />
        ) : section.isError ? (
          <div role="alert" className="flex flex-wrap items-center gap-3 text-sm text-destructive">
            No se pudo cargar esta sección.
            <Button type="button" variant="outline" className="h-11" onClick={section.refetch}>
              Reintentar
            </Button>
          </div>
        ) : (
          <CoverGrid
            entries={section.entries.map((entry) => saver.view(entry))}
            selection={selection}
            hasMore={section.hasMore}
            isLoadingMore={section.isLoadingMore}
            onLoadMore={section.loadMore}
          />
        )}
      </div>
    </section>
  )
}
