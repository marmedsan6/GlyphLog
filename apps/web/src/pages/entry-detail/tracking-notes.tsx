import { Button } from '@/components/ui/button'
import { ENTRY_NOTES_MAX_LENGTH } from '@/components/shared/entry-form/entry-form-schema'
import { useFlushNotesOnLeave } from '@/hooks/useEntrySaver'
import type { EntrySaver } from '@/lib/entry-saver'
import type { EntryResponse } from '@/types'

interface TrackingNotesProps {
  entry: EntryResponse
  saver: EntrySaver
}

// Se guardan al dejar de escribir, al salir del cuadro y al salir de la página. El texto
// a medias vive en el guardador, no en este componente.
export function TrackingNotes({ entry, saver }: TrackingNotesProps) {
  const notes = saver.notesState(entry.id)
  useFlushNotesOnLeave(saver, entry.id)

  const status = notes.saving ? 'Guardando…' : notes.draft !== null ? 'Guardado' : ''

  return (
    <div className="space-y-2">
      <label htmlFor="entry-notes" className="block text-[13px] text-muted-foreground">
        Notas privadas
      </label>
      <textarea
        id="entry-notes"
        rows={5}
        maxLength={ENTRY_NOTES_MAX_LENGTH}
        placeholder="Qué te está pareciendo, por dónde ibas…"
        value={notes.draft ?? entry.notes ?? ''}
        onChange={(event) => saver.setNotesDraft(entry, event.target.value)}
        onBlur={() => saver.flushNotes(entry.id)}
        className="w-full resize-y rounded-[3px] border border-input bg-background p-2 text-base md:text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      />
      {notes.conflict ? (
        <div role="alert" className="space-y-2 rounded-[3px] border border-destructive p-2 text-sm">
          <p className="font-semibold">Las notas cambiaron en otro sitio. Allí pone:</p>
          <p className="max-h-32 overflow-y-auto whitespace-pre-wrap break-words text-muted-foreground">
            {notes.conflict.remote || '(sin notas)'}
          </p>
          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              className="h-11"
              onClick={() => saver.resolveNotesConflict(entry.id, 'mine')}
            >
              Guardar las mías
            </Button>
            <Button
              type="button"
              variant="outline"
              className="h-11"
              onClick={() => saver.resolveNotesConflict(entry.id, 'theirs')}
            >
              Quedarme con las otras
            </Button>
          </div>
        </div>
      ) : notes.failed ? (
        <div className="flex flex-wrap items-center gap-2 text-sm text-destructive">
          No se han guardado las notas.
          <Button
            type="button"
            variant="outline"
            className="h-11"
            onClick={() => saver.flushNotes(entry.id)}
          >
            Guardar notas
          </Button>
        </div>
      ) : (
        <p className="min-h-4 text-xs text-muted-foreground">{status}</p>
      )}
    </div>
  )
}
