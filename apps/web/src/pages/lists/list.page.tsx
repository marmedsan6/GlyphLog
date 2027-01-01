import { Link, useNavigate, useParams } from 'react-router-dom'
import { ArrowLeft, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ErrorState } from '@/components/shared/error-state'
import { CoverGrid, CoverGridSkeleton } from '@/components/shared/library/cover-grid'
import { useEntrySaver } from '@/hooks/useEntrySaver'
import { useListMember } from '@/hooks/useListMember'
import { useDeleteList, useList } from '@/hooks/useLists'
import { toast } from '@/hooks/use-toast'
import type { ListSummary } from '@/services/list.service'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { describeList } from '@/utils/list-rules'
import type { EntryListItem } from '@/types'

const EMPTY_TEXT: Record<ListSummary['kind'], string> = {
  favorites: 'Pulsa el corazón de cualquier portada para guardarla aquí.',
  manual: 'Abre una ficha y pulsa «Añadir a lista».',
  auto: 'No hay entradas con estos filtros.',
}

function RemoveButton({ listId, entry }: { listId: string; entry: EntryListItem }) {
  const { isPending, toggle } = useListMember({ listId, entryId: entry.id, included: true })
  return (
    <button
      type="button"
      aria-label={`Quitar de la lista: ${entry.title}`}
      disabled={isPending}
      onClick={toggle}
      className="min-h-11 self-start rounded-[3px] text-[12.5px] font-semibold text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
    >
      Quitar
    </button>
  )
}

export function ListPage() {
  const { id = '' } = useParams<{ id: string }>()
  const navigate = useNavigate()
  const saver = useEntrySaver()
  const query = useList(id)
  const { mutate: removeList, isPending: isDeleting } = useDeleteList()

  const list = query.data?.pages[0]?.list
  // Con páginas por posición, una obra puede repetirse si la lista cambia entre tandas.
  const entries = [
    ...new Map(
      query.data?.pages.flatMap((page) => page.entries).map((entry) => [entry.id, entry])
    ).values(),
  ].map((entry) => saver.view(entry))

  function handleDelete(): void {
    removeList(id, {
      onSuccess: () => {
        toast({ title: 'Lista borrada', description: 'Las obras siguen en tu colección.' })
        navigate('/lists', { replace: true })
      },
      onError: (error) =>
        toast({
          variant: 'destructive',
          title: 'No se ha podido borrar la lista',
          description: getSaveErrorMessage(error),
        }),
    })
  }

  function renderContent() {
    if (query.isLoading) return <CoverGridSkeleton items={9} />
    if (!list) {
      return (
        <ErrorState
          message={getSaveErrorMessage(query.error)}
          onRetry={() => void query.refetch()}
        />
      )
    }
    if (entries.length === 0) {
      return (
        <p className="rounded-[4px] border-2 border-dashed border-border px-4 py-12 text-center text-sm text-muted-foreground">
          {EMPTY_TEXT[list.kind]}
        </p>
      )
    }
    return (
      <CoverGrid
        entries={entries}
        renderAction={
          list.kind === 'manual'
            ? (entry) => <RemoveButton listId={list.id} entry={entry} />
            : undefined
        }
        hasMore={query.hasNextPage}
        isLoadingMore={query.isFetchingNextPage}
        onLoadMore={() => void query.fetchNextPage()}
      />
    )
  }

  return (
    <div>
      <Link
        to="/lists"
        className="mb-3 inline-flex min-h-11 items-center gap-2 rounded-[3px] text-sm text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <ArrowLeft aria-hidden="true" className="h-4 w-4" />
        Mis listas
      </Link>
      {list && (
        <div className="rule-double mb-5 flex flex-wrap items-end justify-between gap-3">
          <div className="min-w-0">
            <h1 className="break-words font-display text-[26px] font-extrabold leading-tight text-foreground sm:text-4xl">
              {list.name}
            </h1>
            <p className="mt-1 text-sm text-muted-foreground">{describeList(list)}</p>
          </div>
          {list.kind !== 'favorites' && (
            <Button
              type="button"
              variant="outline"
              className="h-11"
              disabled={isDeleting}
              onClick={handleDelete}
            >
              <Trash2 aria-hidden="true" />
              Borrar lista
            </Button>
          )}
        </div>
      )}
      {renderContent()}
    </div>
  )
}
