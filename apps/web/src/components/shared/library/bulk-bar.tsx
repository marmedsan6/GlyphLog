import { useState } from 'react'
import { Trash2, X } from 'lucide-react'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Button } from '@/components/ui/button'
import type { BulkFailure, SelectedEntry } from '@/hooks/useBulkActions'
import { statusesFor, sectionLabel } from '@/utils/library-params'
import type { EntryStatus } from '@/types'

const LISTED_TITLES = 8

interface BulkBarProps {
  selected: SelectedEntry[]
  failures: BulkFailure[]
  busy: boolean
  onStatus: (status: EntryStatus) => void
  onDelete: () => void
  onClose: () => void
}

export function BulkBar({ selected, failures, busy, onStatus, onDelete, onClose }: BulkBarProps) {
  const [confirming, setConfirming] = useState(false)
  const statuses = statusesFor(selected.some((item) => item.type === 'movie') ? 'movie' : null)
  const count = selected.length
  const disabled = busy || count === 0

  return (
    <div className="fixed inset-x-0 bottom-0 z-40 border-t border-border bg-card p-3 pr-20 shadow-popover lg:left-64">
      {failures.length > 0 && (
        <div role="alert" className="mx-auto mb-2 max-h-32 max-w-6xl overflow-y-auto text-sm">
          <p className="font-semibold text-destructive">
            No se han podido cambiar {failures.length}; siguen seleccionadas:
          </p>
          <ul className="list-inside list-disc text-muted-foreground">
            {failures.map((failure) => (
              <li key={failure.item.id}>
                {failure.item.title}: {failure.message}
              </li>
            ))}
          </ul>
        </div>
      )}
      {/* El margen derecho de la barra deja sitio al botón flotante del chat. */}
      <div className="mx-auto grid max-w-6xl grid-cols-[minmax(0,1fr)_auto] items-center gap-2 sm:flex">
        <p aria-live="polite" className="mr-auto text-sm font-semibold">
          {busy ? 'Guardando…' : `${count} ${count === 1 ? 'seleccionada' : 'seleccionadas'}`}
        </p>
        <Button type="button" variant="outline" className="h-11" onClick={onClose} disabled={busy}>
          <X aria-hidden="true" />
          Cancelar
        </Button>
        <select
          aria-label="Cambiar el estado de las seleccionadas"
          value=""
          disabled={disabled}
          onChange={(event) => {
            const status = statuses.find((item) => item === event.target.value)
            if (status) onStatus(status)
          }}
          className="h-11 min-w-0 rounded-[3px] border border-border bg-background px-2 text-sm disabled:opacity-50"
        >
          <option value="">Mover a…</option>
          {statuses.map((item) => (
            <option key={item} value={item}>
              {sectionLabel(
                selected.every((entry) => entry.type === 'movie') ? 'movie' : null,
                item
              )}
            </option>
          ))}
        </select>
        <Button
          type="button"
          variant="destructive"
          className="h-11"
          disabled={disabled}
          onClick={() => setConfirming(true)}
        >
          <Trash2 aria-hidden="true" />
          Borrar
        </Button>
      </div>

      <AlertDialog open={confirming} onOpenChange={setConfirming}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              ¿Eliminar {count} {count === 1 ? 'entrada' : 'entradas'}?
            </AlertDialogTitle>
            <AlertDialogDescription asChild>
              <div className="space-y-2">
                <p>Esta acción no se puede deshacer.</p>
                <ul className="list-inside list-disc">
                  {selected.slice(0, LISTED_TITLES).map((entry) => (
                    <li key={entry.id}>{entry.title}</li>
                  ))}
                  {count > LISTED_TITLES && <li>y {count - LISTED_TITLES} más</li>}
                </ul>
              </div>
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel className="h-11">Cancelar</AlertDialogCancel>
            <AlertDialogAction
              className="h-11 bg-destructive text-destructive-foreground hover:bg-destructive/90"
              onClick={onDelete}
            >
              Eliminar
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  )
}
