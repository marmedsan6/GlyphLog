import { useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router-dom'
import { ArrowLeft, Pencil, Trash2 } from 'lucide-react'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog'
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

// Mismo diálogo que al eliminar una entrada: si falla, lo dice dentro y se puede repetir.
function DeleteListButton({ list }: { list: ListSummary }) {
  const navigate = useNavigate()
  const [open, setOpen] = useState(false)
  const { mutate: removeList, isPending, error, reset } = useDeleteList()

  function handleOpenChange(next: boolean): void {
    reset()
    setOpen(next)
  }

  function handleDelete(): void {
    removeList(list.id, {
      onSuccess: () => {
        toast({ title: 'Lista borrada', description: 'Las obras siguen en tu colección.' })
        navigate('/lists', { replace: true })
      },
    })
  }

  return (
    <AlertDialog open={open} onOpenChange={handleOpenChange}>
      <AlertDialogTrigger asChild>
        <Button type="button" variant="outline" className="h-11">
          <Trash2 aria-hidden="true" />
          Borrar lista
        </Button>
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>¿Borrar lista?</AlertDialogTitle>
          <AlertDialogDescription className="min-w-0 break-words">
            Se borrará <span className="font-medium text-foreground">{list.name}</span>. Las obras
            siguen en tu colección.
          </AlertDialogDescription>
        </AlertDialogHeader>
        {error && (
          <div role="alert" className="rounded-md bg-destructive/10 p-3 text-sm text-destructive">
            {getSaveErrorMessage(error)}
          </div>
        )}
        <AlertDialogFooter>
          <AlertDialogCancel>Cancelar</AlertDialogCancel>
          <AlertDialogAction
            onClick={(event) => {
              event.preventDefault()
              handleDelete()
            }}
            disabled={isPending}
            className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
          >
            {isPending ? 'Borrando...' : 'Borrar lista'}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}

export function ListPage() {
  const { id = '' } = useParams<{ id: string }>()
  const saver = useEntrySaver()
  const query = useList(id)

  const list = query.data?.pages[0]?.list
  // Con páginas por posición, una obra puede repetirse si la lista cambia entre tandas.
  const entries = [
    ...new Map(
      query.data?.pages.flatMap((page) => page.entries).map((entry) => [entry.id, entry])
    ).values(),
  ].map((entry) => saver.view(entry))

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
            <div className="flex flex-wrap gap-2">
              <Button asChild variant="outline" className="h-11">
                <Link to={`/lists/${list.id}/edit`}>
                  <Pencil aria-hidden="true" />
                  Editar lista
                </Link>
              </Button>
              <DeleteListButton list={list} />
            </div>
          )}
        </div>
      )}
      {renderContent()}
    </div>
  )
}
