import { useEffect, useRef, useState } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { LibraryBig, Plus } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ToastAction } from '@/components/ui/toast'
import { ErrorState } from '@/components/shared/error-state'
import { BulkBar } from '@/components/shared/library/bulk-bar'
import { ContinueCard, ContinueCardSkeleton } from '@/components/shared/library/continue-card'
import { CoverGrid, CoverGridSkeleton } from '@/components/shared/library/cover-grid'
import { LibraryFilters } from '@/components/shared/library/library-filters'
import { LibrarySection, SECTION_PAGE_SIZE } from '@/components/shared/library/library-section'
import type { Selection } from '@/components/shared/library/selection'
import { SkeletonScreen } from '@/components/shared/skeleton'
import { useBulkActions, type BulkFailure, type SelectedEntry } from '@/hooks/useBulkActions'
import { useCollapsedSections } from '@/hooks/useCollapsedSections'
import { useSectionEntries } from '@/hooks/useEntries'
import { useFreshEntries } from '@/hooks/useEntry'
import { useEntrySaver } from '@/hooks/useEntrySaver'
import { useInterests } from '@/hooks/useInterests'
import { useLibraryParams } from '@/hooks/useLibraryParams'
import { useStableOrder } from '@/hooks/useStableOrder'
import { useStats } from '@/hooks/useStats'
import { toast } from '@/hooks/use-toast'
import { ENTRY_STATUSES, sectionLabel } from '@/utils/library-params'
import { getNextStep } from '@/utils/tracking'
import type { EntryListItem, EntryStatus } from '@/types'

const CONTINUE_PREVIEW = 6
const CONTINUE_PAGE_SIZE = 100
const CONTINUE_GRID_CLASS =
  'grid grid-cols-1 gap-2 sm:grid-cols-[repeat(auto-fill,minmax(270px,1fr))] sm:gap-3'

function EmptyState({
  title,
  text,
  action,
}: {
  title: string
  text: string
  action: React.ReactNode
}) {
  return (
    <div className="rounded-[4px] border-2 border-dashed border-border bg-card/50 px-8 py-14 text-center">
      <div className="mx-auto mb-4 flex h-12 w-12 items-center justify-center rounded-[3px] border border-border bg-muted/60 text-muted-foreground">
        <LibraryBig className="h-6 w-6" />
      </div>
      <p className="mb-1 font-display text-xl font-extrabold text-foreground">{title}</p>
      <p className="mb-5 text-sm text-muted-foreground">{text}</p>
      {action}
    </div>
  )
}

export function CollectionPage() {
  const navigate = useNavigate()
  const params = useLibraryParams()
  const { type, status, search, sortBy, sortOrder, hasExplicitSort } = params
  const filterKey = [type, status, search, sortBy, sortOrder].join('|')

  const { hidden: hiddenTypes } = useInterests()
  const stats = useStats({ enabled: hiddenTypes.length > 0 })

  const saver = useEntrySaver()
  const bulk = useBulkActions()
  const { isCollapsed, toggle } = useCollapsedSections()
  const [showAllContinue, setShowAllContinue] = useState(false)
  const [selecting, setSelecting] = useState(false)
  const [selected, setSelected] = useState<ReadonlyMap<string, SelectedEntry>>(new Map())
  const [failures, setFailures] = useState<BulkFailure[]>([])
  const continueHeading = useRef<HTMLHeadingElement>(null)

  // Lo seleccionado que deja de verse no se puede cambiar por sorpresa.
  useEffect(() => {
    setSelected(new Map())
    setFailures([])
  }, [filterKey])

  // Sin filtro de estado, la base es «En curso». Con él, el estado elegido. Cualquiera
  // de las dos trae los recuentos de todos los estados.
  const baseStatus: EntryStatus = status ?? 'watching'
  const isContinue = baseStatus === 'watching'
  // «Sigue por aquí» va por actividad; al filtrar solo «En curso» se respeta el orden elegido.
  const byActivity = isContinue && !(status && hasExplicitSort)
  const base = useSectionEntries({
    status: baseStatus,
    filters: {
      type,
      search,
      sortBy: byActivity ? 'updated_at' : sortBy,
      sortOrder: byActivity ? 'desc' : sortOrder,
    },
    pageSize: !isContinue
      ? SECTION_PAGE_SIZE
      : status || showAllContinue
        ? CONTINUE_PAGE_SIZE
        : CONTINUE_PREVIEW,
  })
  const stable = useStableOrder(base.entries, filterKey)
  const shown = useFreshEntries(stable.items, base.entries)

  const counts = base.counts
  const total = counts ? ENTRY_STATUSES.reduce((sum, item) => sum + counts[item], 0) : 0
  const hasFilters = !!(type || search || status)

  const selection: Selection = {
    selecting,
    isSelected: (id) => selected.has(id),
    toggle: (entry) => {
      setSelected((current) => {
        const next = new Map(current)
        if (!next.delete(entry.id)) {
          next.set(entry.id, {
            id: entry.id,
            title: entry.title,
            status: entry.status,
            type: entry.type,
          })
        }
        return next
      })
    },
  }

  function closeSelection(): void {
    setSelecting(false)
    setSelected(new Map())
    setFailures([])
  }

  function handleStep(entry: EntryListItem): void {
    // Se calcula con lo pendiente incluido: cinco toques seguidos suman cinco.
    const step = getNextStep(saver.view(entry))
    if (step.kind !== 'advance' && step.kind !== 'complete') return
    stable.freeze()
    saver.change(
      entry,
      step.kind === 'complete' ? { status: 'completed' } : { current_progress: step.value },
      { onRate: () => navigate(`/entries/${entry.id}#nota`) }
    )
  }

  function keepFailed(failed: BulkFailure[]): void {
    setFailures(failed)
    setSelected(new Map(failed.map(({ item }) => [item.id, item])))
    if (failed.length === 0) setSelecting(false)
  }

  async function handleBulkStatus(nextStatus: EntryStatus): Promise<void> {
    const items = [...selected.values()]
    stable.release()
    const failed = await bulk.setStatus(items, () => nextStatus)
    keepFailed(failed)

    const failedIds = new Set(failed.map(({ item }) => item.id))
    const changed = items.filter((item) => !failedIds.has(item.id))
    if (changed.length === 0) return
    toast({
      title: `${changed.length} ${changed.length === 1 ? 'entrada' : 'entradas'} a «${sectionLabel(type, nextStatus)}»`,
      duration: 8000,
      action: (
        <ToastAction
          altText="Deshacer"
          className="h-11"
          onClick={() => {
            void bulk
              .setStatus(changed, (item) => item.status)
              .then((notUndone) =>
                toast(
                  notUndone.length === 0
                    ? { title: 'Cambio deshecho' }
                    : {
                        variant: 'destructive',
                        title: 'No se ha podido deshacer todo',
                        description: notUndone.map(({ item }) => item.title).join(', '),
                      }
                )
              )
          }}
        >
          Deshacer
        </ToastAction>
      ),
    })
  }

  async function handleBulkDelete(): Promise<void> {
    const items = [...selected.values()]
    stable.release()
    const failed = await bulk.remove(items)
    keepFailed(failed)
    const deleted = items.length - failed.length
    if (deleted > 0) {
      toast({ title: `${deleted} ${deleted === 1 ? 'entrada eliminada' : 'entradas eliminadas'}` })
    }
  }

  const continueEntries = shown.map((entry) => saver.view(entry))
  const hidden = base.total - continueEntries.length

  const continueSection = (
    <section aria-labelledby="library-continue-heading">
      <h2
        id="library-continue-heading"
        ref={continueHeading}
        tabIndex={-1}
        className="mb-3 font-display text-lg font-extrabold focus:outline-none"
      >
        Sigue por aquí
      </h2>
      <ul className={CONTINUE_GRID_CLASS}>
        {continueEntries.map((entry) => (
          <li key={entry.id} className="min-w-0">
            <ContinueCard
              entry={entry}
              selecting={selecting}
              selected={selected.has(entry.id)}
              onToggle={() => selection.toggle(entry)}
              onStep={() => handleStep(entry)}
            />
          </li>
        ))}
      </ul>
      {hidden > 0 && (
        <Button
          type="button"
          variant="outline"
          className="mt-3 h-11 w-full sm:w-auto"
          disabled={base.isLoadingMore}
          onClick={() => {
            if (!status && !showAllContinue) setShowAllContinue(true)
            else base.loadMore()
            // El botón desaparece al cargar el resto: el foco se queda en la sección.
            continueHeading.current?.focus({ preventScroll: true })
          }}
        >
          {!status && !showAllContinue ? `Ver las ${hidden} restantes` : 'Ver más'}
        </Button>
      )}
    </section>
  )

  function renderContent() {
    if (base.isLoading) {
      // «Sigue por aquí» son filas bajas: el esqueleto tiene que tener ese alto, no el
      // de una portada, o la lista pega un salto al cargar.
      if (!isContinue) return <CoverGridSkeleton items={9} />
      return (
        <SkeletonScreen label="Cargando tus entradas en curso…">
          <ul className={CONTINUE_GRID_CLASS}>
            {Array.from({ length: CONTINUE_PREVIEW }, (_, index) => (
              <li key={index} className="min-w-0">
                <ContinueCardSkeleton />
              </li>
            ))}
          </ul>
        </SkeletonScreen>
      )
    }
    if (base.isError && !counts) {
      return (
        <ErrorState
          message="No se pudo cargar tu colección. Inténtalo de nuevo."
          onRetry={base.refetch}
        />
      )
    }
    if (total === 0) {
      return type || search ? (
        <EmptyState
          title="Sin resultados"
          text="No hay entradas con estos filtros."
          action={
            <Button type="button" variant="outline" className="h-11" onClick={params.clearFilters}>
              Quitar filtros
            </Button>
          }
        />
      ) : (
        <EmptyState
          title="Tu estantería está vacía"
          text="Aún no tienes entradas en tu colección."
          action={
            <Button asChild variant="ink" className="h-11">
              <Link to="/entries/new">Crear primera entrada</Link>
            </Button>
          }
        />
      )
    }

    if (status) {
      if (stable.items.length === 0 && counts?.[status] === 0) {
        return (
          <EmptyState
            title="Sin resultados"
            text={`No tienes entradas en «${sectionLabel(type, status)}»${hasFilters && (type || search) ? ' con estos filtros' : ''}.`}
            action={
              <Button
                type="button"
                variant="outline"
                className="h-11"
                onClick={() => params.setStatus(null)}
              >
                Ver todos los estados
              </Button>
            }
          />
        )
      }
      if (status === 'watching') return continueSection
      return (
        <section aria-labelledby="library-status-heading">
          <h2 id="library-status-heading" className="mb-3 font-display text-lg font-extrabold">
            {sectionLabel(type, status)}{' '}
            <span className="font-sans text-sm font-normal text-muted-foreground">
              {counts?.[status]}
            </span>
          </h2>
          <CoverGrid
            entries={base.entries.map((entry) => saver.view(entry))}
            selection={selection}
            hasMore={!!base.hasMore}
            isLoadingMore={base.isLoadingMore}
            onLoadMore={base.loadMore}
          />
        </section>
      )
    }

    return (
      <>
        {continueEntries.length > 0 && continueSection}
        {ENTRY_STATUSES.filter((item) => item !== 'watching' && (counts?.[item] ?? 0) > 0).map(
          (item) => (
            <LibrarySection
              key={item}
              status={item}
              count={counts?.[item] ?? 0}
              filters={params}
              collapsed={isCollapsed(item)}
              onToggle={() => toggle(item)}
              selection={selection}
            />
          )
        )}
      </>
    )
  }

  return (
    <div className={selecting ? 'space-y-5 pb-40' : 'space-y-5'}>
      <div className="rule-double flex items-end justify-between gap-3">
        <div>
          <h1 className="font-display text-[26px] font-extrabold leading-tight text-foreground sm:text-4xl">
            Mi Colección
          </h1>
          <p className="mt-1 min-h-5 text-sm text-muted-foreground">
            {counts &&
              `${total} ${total === 1 ? 'entrada' : 'entradas'}, ${counts.watching} en curso`}
          </p>
        </div>
        <Button asChild variant="ink" className="h-11 shrink-0">
          <Link to="/entries/new">
            <Plus className="h-4 w-4" />
            Nueva entrada
          </Link>
        </Button>
      </div>

      <LibraryFilters
        type={type}
        // Hasta saber que no hay ninguna obra de un tipo, su filtro se queda.
        hiddenTypes={stats.data ? hiddenTypes.filter((item) => !stats.data.by_type[item]) : []}
        status={status}
        sortBy={sortBy}
        sortOrder={sortOrder}
        selecting={selecting}
        onTypeChange={params.setType}
        onStatusChange={params.setStatus}
        onSortChange={params.setSort}
        onToggleSelecting={() => (selecting ? closeSelection() : setSelecting(true))}
      />

      {search && (
        <div className="flex items-center justify-between gap-2 rounded-[4px] border border-border bg-card px-3 py-1 text-sm">
          <p className="min-w-0 break-words text-muted-foreground">
            Resultados de búsqueda para "
            <span className="font-semibold text-foreground">{search}</span>"
          </p>
          <Button variant="ghost" onClick={params.clearSearch} className="h-11 shrink-0 text-xs">
            Quitar búsqueda
          </Button>
        </div>
      )}

      {renderContent()}

      {selecting && (
        <BulkBar
          selected={[...selected.values()]}
          failures={failures}
          busy={bulk.isRunning}
          onStatus={(value) => void handleBulkStatus(value)}
          onDelete={() => void handleBulkDelete()}
          onClose={closeSelection}
        />
      )}
    </div>
  )
}
