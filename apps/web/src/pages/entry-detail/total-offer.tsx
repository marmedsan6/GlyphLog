import { Button } from '@/components/ui/button'
import { useToast } from '@/hooks/use-toast'
import { useUpdateEntry } from '@/hooks/useUpdateEntry'
import type { EntrySaver } from '@/lib/entry-saver'
import { getApiErrorMessage } from '@/utils/api-errors'
import { CATALOG_NAMES, getLargerTotal } from '@/utils/entry-details'
import type { EntryDetails, EntryResponse } from '@/types'

interface TotalOfferProps {
  entry: EntryResponse
  details: EntryDetails | undefined
  saver: EntrySaver
}

// Un total escrito a mano no se cambia solo: se ofrece el del catálogo.
export function TotalOffer({ entry, details, saver }: TotalOfferProps) {
  const { toast } = useToast()
  const { mutateAsync, isPending } = useUpdateEntry(entry.id)
  const total = getLargerTotal(entry, details)
  if (total === null) return null

  async function handleUpdate(progress_total: number) {
    try {
      await saver.whenIdle(entry.id)
      await mutateAsync({ progress_total })
    } catch (error) {
      toast({
        variant: 'destructive',
        title: 'Error al guardar',
        description: getApiErrorMessage(error),
      })
    }
  }

  return (
    <div className="space-y-2 rounded-[3px] bg-muted p-2.5 text-[13px]">
      <p>
        Según {CATALOG_NAMES[entry.type]}, tiene {total}{' '}
        {entry.type === 'manga' ? 'capítulos' : 'episodios'}.
      </p>
      <Button
        type="button"
        variant="outline"
        className="h-11 w-full"
        disabled={isPending}
        onClick={() => void handleUpdate(total)}
      >
        {isPending ? 'Guardando…' : `Usar ${total} como total`}
      </Button>
    </div>
  )
}
