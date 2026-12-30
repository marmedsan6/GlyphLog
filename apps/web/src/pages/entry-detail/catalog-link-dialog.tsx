import { getTypeLabel } from '@/utils/entry-labels'
import { useState } from 'react'
import { Link2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { useToast } from '@/hooks/use-toast'
import { useDebounce } from '@/hooks/useDebounce'
import { useLinkEntry } from '@/hooks/useEntryDetails'
import { useExternalSearch } from '@/hooks/useExternalSearch'
import { cn } from '@/lib/utils'
import type { EntrySaver } from '@/lib/entry-saver'
import { getApiErrorMessage } from '@/utils/api-errors'
import { CATALOG_NAMES } from '@/utils/entry-details'
import type { EntryResponse } from '@/types'

interface CatalogLinkDialogProps {
  entry: EntryResponse
  saver: EntrySaver
}

function LinkForm({ entry, saver, onDone }: CatalogLinkDialogProps & { onDone: () => void }) {
  const { toast } = useToast()
  const [search, setSearch] = useState(entry.title)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const debounced = useDebounce(search, 500)
  const { results, isLoading, isError } = useExternalSearch(debounced, entry.type)
  const { mutateAsync, isPending, error } = useLinkEntry(entry.id)
  const works = results.filter((work) => work.external_id && work.type === entry.type)
  const selected = works.find((work) => work.external_id === selectedId)
  const catalog = CATALOG_NAMES[entry.type]
  const isTyping = search !== debounced

  async function handleLink() {
    if (!selected?.external_id) return
    try {
      // Sin pisarse con un guardado del seguimiento que aún esté en camino.
      await saver.whenIdle(entry.id)
      await mutateAsync(selected.external_id)
      toast({ title: 'Vinculada con el catálogo', description: selected.title })
      onDone()
    } catch {
      // El aviso sale en el diálogo, que sigue abierto.
    }
  }

  return (
    <>
      <div className="space-y-2">
        <Label htmlFor="catalog-search">Buscar en {catalog}</Label>
        <Input
          id="catalog-search"
          className="h-11"
          value={search}
          onChange={(event) => {
            setSearch(event.target.value)
            setSelectedId(null)
          }}
        />
      </div>
      <div aria-live="polite" className="text-sm text-muted-foreground empty:hidden">
        {search.trim().length < 3
          ? 'Escribe al menos 3 letras.'
          : isLoading || isTyping
            ? 'Buscando…'
            : isError
              ? `${catalog} no responde. Prueba dentro de un minuto.`
              : works.length === 0
                ? 'Sin resultados. Prueba con el título original o en inglés.'
                : null}
      </div>
      {works.length > 0 && !isTyping && (
        <ul className="max-h-[45vh] space-y-1.5 overflow-y-auto p-0.5" aria-label="Resultados">
          {works.map((work) => (
            <li key={work.external_id}>
              <button
                type="button"
                aria-pressed={work.external_id === selectedId}
                onClick={() => setSelectedId(work.external_id ?? null)}
                className={cn(
                  'grid w-full grid-cols-[44px_minmax(0,1fr)] items-center gap-3 rounded-[4px] border p-2 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                  work.external_id === selectedId
                    ? 'border-primary bg-muted'
                    : 'border-border bg-card hover:border-foreground/30'
                )}
              >
                <EntryCover coverImage={work.cover_image ?? null} className="w-full" />
                <span className="min-w-0">
                  <span className="line-clamp-2 break-words text-sm font-semibold">
                    {work.title}
                  </span>
                  <span className="text-[13px] text-muted-foreground">
                    {getTypeLabel(work.type)} · {work.year ?? 'Sin año'}
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {getApiErrorMessage(error)}
        </p>
      )}
      <DialogFooter>
        <Button
          type="button"
          className="h-11"
          disabled={!selected || isPending}
          onClick={() => void handleLink()}
        >
          {isPending ? 'Vinculando…' : 'Vincular con esta obra'}
        </Button>
      </DialogFooter>
    </>
  )
}

export function CatalogLinkDialog({ entry, saver }: CatalogLinkDialogProps) {
  const [open, setOpen] = useState(false)

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button type="button" variant="outline" className="h-11">
          <Link2 aria-hidden="true" />
          Vincular con el catálogo
        </Button>
      </DialogTrigger>
      <DialogContent className="max-h-[92vh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>Vincular con el catálogo</DialogTitle>
          <DialogDescription>
            Elige la obra que corresponde a «{entry.title}». Solo se completan los datos que te
            falten; tu seguimiento no cambia.
          </DialogDescription>
        </DialogHeader>
        <LinkForm entry={entry} saver={saver} onDone={() => setOpen(false)} />
      </DialogContent>
    </Dialog>
  )
}
