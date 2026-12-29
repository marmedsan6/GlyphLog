import { useState } from 'react'
import { useNavigate, useParams } from 'react-router-dom'
import { ArrowLeft, Pencil, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { useToast } from '@/hooks/use-toast'
import { useEntry } from '@/hooks/useEntry'
import { useEntrySaver } from '@/hooks/useEntrySaver'
import { useUpdateEntry } from '@/hooks/useUpdateEntry'
import { useDeleteEntry } from '@/hooks/useDeleteEntry'
import { useResetProgress } from '@/hooks/useResetProgress'
import { getApiErrorMessage, isConflictError } from '@/utils/api-errors'
import { ErrorState } from '@/components/shared/error-state'
import { EntryDetailSkeleton } from './entry-detail-skeleton'
import { EntryDetailView } from './entry-detail-view'
import { EntryCorrectionForm } from './entry-correction-form'
import {
  ResetProgressModal,
  type ResetProgressModalConfig,
} from '@/components/shared/reset-progress-modal'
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
import type { EntryCorrection } from '@/types'

export function EntryDetailPage() {
  const { id } = useParams<{ id: string }>()
  // La ficha se reutiliza al cambiar de entrada: la clave descarta lo escrito a medias.
  return <EntryDetail key={id} entryId={id ?? ''} />
}

function EntryDetail({ entryId }: { entryId: string }) {
  const navigate = useNavigate()
  const { toast } = useToast()
  const [isEditing, setIsEditing] = useState(false)
  const [deleteDialogOpen, setDeleteDialogOpen] = useState(false)
  const [deleteError, setDeleteError] = useState<string | null>(null)
  const [resetModalOpen, setResetModalOpen] = useState(false)
  const [pendingUpdate, setPendingUpdate] = useState<EntryCorrection | null>(null)
  const [resetModalConfig, setResetModalConfig] = useState<ResetProgressModalConfig>({
    type: 'anime',
    progress_total: null,
  })

  const saver = useEntrySaver()
  const { data, isLoading, isError, error, refetch } = useEntry(entryId)
  const entry = data && saver.view(data)
  const { mutateAsync: updateEntryAsync, isPending: isUpdating } = useUpdateEntry(entryId)
  const { mutateAsync: deleteEntryAsync, isPending: isDeleting } = useDeleteEntry()
  const { mutateAsync: resetProgressAsync, isPending: isResetting } = useResetProgress(entryId)

  async function handleCorrection(changes: EntryCorrection) {
    if (!entry) return
    if (Object.keys(changes).length === 0) {
      setIsEditing(false)
      return
    }
    try {
      // Sin pisarse con un guardado del seguimiento que aún esté en camino.
      await saver.whenIdle(entryId)
      await updateEntryAsync(changes)
      setIsEditing(false)
      toast({
        title: 'Entrada actualizada',
        description: 'Los cambios se han guardado correctamente.',
      })
    } catch (err) {
      if (isConflictError(err) && changes.type && entry.has_history) {
        setPendingUpdate(changes)
        setResetModalConfig({ type: changes.type, progress_total: changes.progress_total })
        setResetModalOpen(true)
        return
      }

      toast({
        variant: 'destructive',
        title: 'Error al guardar',
        description: getApiErrorMessage(err),
      })
    }
  }

  async function handleResetConfirm(reason: string | null) {
    if (!pendingUpdate) return

    await resetProgressAsync({
      reason,
      new_type: pendingUpdate.type,
      new_progress_total: pendingUpdate.progress_total ?? null,
    })

    await updateEntryAsync(pendingUpdate)
    setPendingUpdate(null)
    setIsEditing(false)
    toast({
      title: 'Progreso reiniciado',
      description: 'La configuración se ha actualizado y el historial se ha reiniciado.',
    })
  }

  async function handleDelete(): Promise<void> {
    setDeleteError(null)

    try {
      await saver.whenIdle(entryId)
      await deleteEntryAsync(entryId)
      saver.forget(entryId)
      setDeleteDialogOpen(false)
      toast({
        title: 'Entrada eliminada',
        description: 'La entrada se ha eliminado correctamente.',
      })
      navigate('/collection')
    } catch (err) {
      setDeleteError(getApiErrorMessage(err))
    }
  }

  if (isLoading) {
    return <EntryDetailSkeleton />
  }

  if (isError || !entry) {
    return (
      <ErrorState
        message={error?.message || 'No se pudo cargar la entrada.'}
        onRetry={refetch}
        showBackButton
      />
    )
  }

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between gap-2">
        <Button
          variant="outline"
          className="h-11 px-3 sm:px-4"
          onClick={() => navigate('/collection')}
        >
          <ArrowLeft aria-hidden="true" />
          Volver
        </Button>

        {!isEditing && (
          <div className="flex gap-2">
            <Button
              type="button"
              variant="outline"
              className="h-11 px-3 sm:px-4"
              onClick={() => setIsEditing(true)}
              data-testid="edit-button"
            >
              <Pencil aria-hidden="true" className="hidden sm:block" />
              Corregir datos
            </Button>
            <AlertDialog open={deleteDialogOpen} onOpenChange={setDeleteDialogOpen}>
              <AlertDialogTrigger asChild>
                <Button
                  variant="destructive"
                  className="h-11 px-3 sm:px-4"
                  data-testid="delete-button"
                >
                  <Trash2 aria-hidden="true" className="hidden sm:block" />
                  Eliminar
                </Button>
              </AlertDialogTrigger>
              <AlertDialogContent>
                <AlertDialogHeader>
                  <AlertDialogTitle>¿Eliminar entrada?</AlertDialogTitle>
                  <AlertDialogDescription>
                    Esta acción no se puede deshacer. Se eliminará permanentemente
                    <span className="font-medium text-foreground"> {entry.title}</span>.
                  </AlertDialogDescription>
                </AlertDialogHeader>

                {deleteError && (
                  <div className="rounded-md bg-destructive/10 p-3 text-sm text-destructive">
                    {deleteError}
                  </div>
                )}

                <AlertDialogFooter>
                  <AlertDialogCancel onClick={() => setDeleteError(null)}>
                    Cancelar
                  </AlertDialogCancel>
                  <AlertDialogAction
                    onClick={(event) => {
                      event.preventDefault()
                      void handleDelete()
                    }}
                    disabled={isDeleting}
                    className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
                  >
                    {isDeleting ? 'Eliminando...' : 'Eliminar'}
                  </AlertDialogAction>
                </AlertDialogFooter>
              </AlertDialogContent>
            </AlertDialog>
          </div>
        )}
      </div>

      {isEditing ? (
        <EntryCorrectionForm
          entry={entry}
          onSubmit={handleCorrection}
          onCancel={() => setIsEditing(false)}
          isSubmitting={isUpdating}
        />
      ) : (
        <EntryDetailView entry={entry} saver={saver} />
      )}

      <ResetProgressModal
        open={resetModalOpen}
        onOpenChange={setResetModalOpen}
        config={resetModalConfig}
        onConfirm={handleResetConfirm}
        isLoading={isResetting || isUpdating}
      />
    </div>
  )
}
