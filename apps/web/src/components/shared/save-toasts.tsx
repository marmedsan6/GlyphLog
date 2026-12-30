import { formatSeriesProgress } from '@/utils/series-progress'
import { ToastAction } from '@/components/ui/toast'
import { toast } from '@/hooks/use-toast'
import type { EntrySaver, SaverEvent, TrackingField, UndoGroup } from '@/lib/entry-saver'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { getStatusLabel } from '@/utils/entry-labels'
import { formatAmount, isAtTotal, isUpToDate } from '@/utils/tracking'
import type { EntryResponse } from '@/types'

// Avisos del guardado. Los anuncia Radix al lector de pantalla y no roban el foco.

const UNDO_DURATION_MS = 8000
// Sin pasar el ratón por encima, el botón de cerrar del aviso no se ve.
const TOAST_CLASS =
  'flex-col items-start gap-3 space-x-0 p-4 pr-12 sm:flex-row sm:items-center [&_[toast-close]]:right-0 [&_[toast-close]]:top-0 [&_[toast-close]]:flex [&_[toast-close]]:h-11 [&_[toast-close]]:w-11 [&_[toast-close]]:items-center [&_[toast-close]]:justify-center [&_[toast-close]]:opacity-100'

const FIELD_NAMES: Record<TrackingField, string> = {
  status: 'el estado',
  current_progress: 'el progreso',
  rating: 'la nota',
  notes: 'las notas privadas',
}

// Solo queda a la vista el último aviso con «Deshacer».
let dismissLast: (() => void) | null = null

interface Action {
  label: string
  run: () => void
}

function actionButtons(actions: Action[]) {
  return (
    <div className="flex shrink-0 flex-wrap gap-2">
      {actions.map((action) => (
        <ToastAction
          key={action.label}
          altText={action.label}
          className="h-11"
          onClick={action.run}
        >
          {action.label}
        </ToastAction>
      ))}
    </div>
  )
}

function show(
  title: string,
  description: string,
  actions: Action[],
  group?: UndoGroup,
  saver?: EntrySaver
): void {
  dismissLast?.()
  const handle = toast({
    title,
    description,
    duration: UNDO_DURATION_MS,
    className: TOAST_CLASS,
    action: actions.length > 0 ? actionButtons(actions) : undefined,
    onOpenChange: (open) => {
      if (!open && group) saver?.endGroup(group)
    },
  })
  dismissLast = handle.dismiss
}

function progressText(entry: EntryResponse): string {
  if (entry.current_progress == null) return 'Sin progreso'
  if (entry.type === 'series') return formatSeriesProgress(entry.current_progress, entry.seasons)
  if (entry.type === 'movie') return getStatusLabel(entry.type, entry.status)
  const value = formatAmount(entry.current_progress)
  if (entry.type === 'game') return `${value} h`
  return `${entry.type === 'manga' ? 'Capítulo' : 'Episodio'} ${value}`
}

function showSaved(saver: EntrySaver, entry: EntryResponse, group: UndoGroup): void {
  const actions: Action[] = []
  const undo: Action = { label: 'Deshacer', run: () => saver.undo(group) }
  const status = getStatusLabel(entry.type, entry.status)
  const moved = group.before.status !== undefined && group.before.status !== entry.status
  let description: string

  if (group.kind === 'progress') {
    description = progressText(entry)
    if (moved && entry.status === 'completed') {
      description += '. Completada.'
      if (entry.rating == null && group.onRate) {
        description += ' ¿Qué nota le pones?'
        actions.push({ label: 'Puntuar', run: group.onRate })
      }
    } else if (
      entry.type !== 'game' &&
      entry.status !== 'completed' &&
      entry.release_status == null &&
      !isUpToDate(entry) &&
      isAtTotal(entry)
    ) {
      description += '. No sabemos si ha terminado.'
      actions.push({
        label: 'Marcar como completada',
        run: () => saver.change(entry, { status: 'completed' }, { onRate: group.onRate }),
      })
    } else {
      if (moved) description += `. Pasa a ${status}.`
      else if (isUpToDate(entry)) description += '. Al día.'
    }
  } else if (group.kind === 'status') {
    description = `Estado: ${status}`
    if (entry.status === 'completed' && entry.rating == null && group.onRate) {
      actions.push({ label: 'Puntuar', run: group.onRate })
    }
  } else if (group.kind === 'rating') {
    description = entry.rating == null ? 'Nota quitada' : `Tu nota: ${formatAmount(entry.rating)}`
  } else {
    description = 'Notas guardadas'
  }

  actions.push(undo)
  show(entry.title, description, actions, group, saver)
}

export function notifySaveEvent(saver: EntrySaver, event: SaverEvent): void {
  switch (event.type) {
    case 'saved':
      showSaved(saver, event.entry, event.group)
      return
    case 'undone':
      show(event.entry.title, 'Cambio deshecho', [])
      return
    case 'failed': {
      const fields = (Object.keys(event.patch) as TrackingField[])
        .filter((field) => !(field === 'status' && 'current_progress' in event.patch))
        .map((field) => FIELD_NAMES[field])
        .join(' ni ')
      toast({
        variant: 'destructive',
        title: `No se ha guardado ${fields} de «${event.entry.title}»`,
        description: getSaveErrorMessage(event.error),
        duration: Infinity,
        className: TOAST_CLASS,
        action: actionButtons([{ label: 'Reintentar', run: event.retry }]),
      })
      return
    }
    case 'conflict': {
      const lost = event.lost
        .filter((field) => !(field === 'status' && event.lost.includes('current_progress')))
        .map((field) => FIELD_NAMES[field])
        .join(' ni ')
      const parts = ['Hemos cargado la versión nueva.']
      if (lost) parts.push(`No se ha guardado ${lost}.`)
      if (event.notesConflict) {
        parts.push('Tus notas siguen en el cuadro: elige en la ficha cuáles guardar.')
      }
      toast({
        variant: 'destructive',
        title: `«${event.entry.title}» ha cambiado en otro sitio`,
        description: parts.join(' '),
        duration: Infinity,
        className: TOAST_CLASS,
      })
    }
  }
}
