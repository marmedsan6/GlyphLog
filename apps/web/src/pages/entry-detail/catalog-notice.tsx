import { Button } from '@/components/ui/button'
import type { useEntryDetails } from '@/hooks/useEntryDetails'
import type { EntrySaver } from '@/lib/entry-saver'
import { CATALOG_NAMES, SOURCE_NAMES } from '@/utils/entry-details'
import type { EntryResponse } from '@/types'
import { CatalogLinkDialog } from './catalog-link-dialog'

interface CatalogNoticeProps {
  entry: EntryResponse
  saver: EntrySaver
  query: ReturnType<typeof useEntryDetails>
}

// Qué pasa con el catálogo cuando no hay datos: cargando, caído o sin vincular.
export function CatalogNotice({ entry, saver, query }: CatalogNoticeProps) {
  const { data: details, isError, isFetching, refetch } = query

  if (!details && !isError) {
    return (
      <div role="status" className="animate-pulse space-y-3">
        <span className="sr-only">Cargando la información de la obra…</span>
        <div className="h-20 w-full rounded bg-muted" />
        <div className="h-4 w-1/3 rounded bg-muted" />
        <div className="h-4 w-full rounded bg-muted" />
        <div className="h-4 w-2/3 rounded bg-muted" />
      </div>
    )
  }

  const down = details?.unavailable.map((source) => SOURCE_NAMES[source]) ?? []
  if (isError || down.length > 0) {
    return (
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-[4px] border border-border bg-card p-3 text-sm">
        <p>
          {down.length > 0
            ? `${down.join(' y ')} no responde ahora mismo.`
            : 'No se ha podido cargar la información de la obra.'}{' '}
          Tu seguimiento funciona igual.
        </p>
        <Button
          type="button"
          variant="outline"
          className="h-11"
          disabled={isFetching}
          onClick={() => void refetch()}
        >
          {isFetching ? 'Reintentando…' : 'Reintentar'}
        </Button>
      </div>
    )
  }

  if (details?.overview) return null
  return (
    <div className="space-y-3 rounded-[4px] border border-border bg-card p-4">
      <p className="text-sm">
        {entry.external_id
          ? `${CATALOG_NAMES[entry.type]} no tiene la obra con la que está vinculada esta entrada. Vincúlala`
          : 'Esta entrada no está vinculada con ninguna obra. Vincúlala'}{' '}
        para ver sinopsis, notas y obras relacionadas.
      </p>
      <CatalogLinkDialog entry={entry} saver={saver} />
    </div>
  )
}
