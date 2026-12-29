import { Link } from 'react-router-dom'
import { Plus } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { TypeTag } from '@/components/shared/library/type-tag'
import { useToast } from '@/hooks/use-toast'
import { useCreateEntry } from '@/hooks/useCreateEntry'
import { getApiErrorMessage } from '@/utils/api-errors'
import { relatedToEntry } from '@/utils/discover-entry'
import { RELATION_LABELS } from '@/utils/entry-details'
import { getStatusLabel } from '@/utils/entry-labels'
import type { EntryDetails, RelatedItem } from '@/types'
import { DetailBlock } from './detail-block'

function RelatedCard({ item }: { item: RelatedItem }) {
  const { toast } = useToast()
  const createEntry = useCreateEntry({
    onSuccess: () => toast({ title: 'Añadido a tu biblioteca', description: item.title }),
    onError: (error) =>
      toast({
        variant: 'destructive',
        title: `No se ha podido añadir «${item.title}»`,
        description: getApiErrorMessage(error),
      }),
  })
  // Hasta que la ficha se vuelva a pedir, lo recién añadido ya enlaza a su entrada.
  const entryId = item.entry_id ?? createEntry.data?.id
  const status = item.entry_status ?? createEntry.data?.status

  return (
    <li className="grid grid-cols-[64px_minmax(0,1fr)] gap-3 rounded-[4px] border border-border bg-card p-2.5">
      <EntryCover coverImage={item.cover_image} className="w-full self-start" />
      <div className="flex min-w-0 flex-col gap-1">
        <span className="text-[13px] text-muted-foreground">{RELATION_LABELS[item.relation]}</span>
        <span className="line-clamp-2 break-words text-sm font-semibold leading-tight">
          {item.title}
        </span>
        <span className="flex items-center gap-1.5 text-xs text-muted-foreground">
          <TypeTag type={item.type} />
          {item.year}
        </span>
        <div className="mt-auto pt-1">
          {entryId ? (
            <Link
              to={`/entries/${entryId}`}
              aria-label={`Abrir tu ficha de ${item.title}`}
              className="inline-flex min-h-11 items-center text-[13px] font-semibold text-success underline underline-offset-4 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              En tu biblioteca{status && `: ${getStatusLabel(item.type, status)}`}
            </Link>
          ) : (
            <Button
              type="button"
              variant="outline"
              className="h-11"
              aria-label={`Añadir ${item.title}`}
              disabled={createEntry.isPending}
              onClick={() => createEntry.mutate(relatedToEntry(item))}
            >
              <Plus aria-hidden="true" />
              {createEntry.isPending ? 'Añadiendo…' : 'Añadir'}
            </Button>
          )}
        </div>
      </div>
    </li>
  )
}

export function RelatedTab({ related }: { related: NonNullable<EntryDetails['related']> }) {
  return (
    <DetailBlock title="Relacionado" attribution={related.attribution}>
      <ul className="grid gap-2 sm:grid-cols-2">
        {related.items.map((item) => (
          <RelatedCard key={`${item.type}-${item.external_id}`} item={item} />
        ))}
      </ul>
    </DetailBlock>
  )
}
