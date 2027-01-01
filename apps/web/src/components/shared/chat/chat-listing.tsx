import { useId } from 'react'
import { Link } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { EntryCover } from '@/components/shared/library/entry-cover'
import { Skeleton, SkeletonScreen } from '@/components/shared/skeleton'
import { useToast } from '@/hooks/use-toast'
import { useCreateEntry } from '@/hooks/useCreateEntry'
import { useListing } from '@/hooks/useListing'
import type { ListingItem, ListingQuery } from '@/services/ai.service'
import { getApiErrorMessage } from '@/utils/api-errors'
import { listingToEntry } from '@/utils/discover-entry'
import { formatScore } from '@/utils/discover-format'
import { getListingTitle } from '@/utils/listing-title'

// El ancho lo marca la burbuja, no la pantalla: el mismo listado sale en el chat flotante.
const GRID_CLASS = 'grid grid-cols-[repeat(auto-fill,minmax(110px,1fr))] gap-x-2.5 gap-y-3'
const ACTION_CLASS =
  'inline-flex min-h-11 items-center self-start text-[13px] font-semibold underline-offset-4 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring'
const PAGE_SIZE = 12

/** Listado pedido en el chat, del catálogo o de la colección. «Ver más» no gasta IA. */
export function ChatListing({ query }: { query: ListingQuery }) {
  const titleId = useId()
  const listing = useListing(query)
  const items = listing.data?.pages.flatMap((page) => page.items) ?? []
  // Entre dos páginas el catálogo puede reordenarse y repetir una obra.
  const unique = [...new Map(items.map((item) => [cardKey(item), item])).values()]

  return (
    <section aria-labelledby={titleId} className="mt-3">
      <h3 id={titleId} className="mb-2 text-sm font-semibold">
        {getListingTitle(query)}
      </h3>
      {listing.isPending && <ListingSkeleton />}
      {listing.data && unique.length === 0 && (
        <p className="text-muted-foreground">No hay nada con esos filtros.</p>
      )}
      {unique.length > 0 && (
        <ul className={GRID_CLASS}>
          {unique.map((item) => (
            <ListingCard
              key={cardKey(item)}
              item={item}
              linkLabel={query.source === 'collection' ? 'Ver ficha' : undefined}
            />
          ))}
        </ul>
      )}
      {listing.isError && (
        <p role="alert" className="mt-3 text-destructive">
          {getApiErrorMessage(listing.error, 'No se ha podido cargar el listado.')}
        </p>
      )}
      {(listing.hasNextPage || listing.isError) && (
        <Button
          type="button"
          variant="outline"
          className="mt-3 h-11 w-full sm:w-auto"
          disabled={listing.isFetching}
          onClick={() => void (listing.data ? listing.fetchNextPage() : listing.refetch())}
        >
          {listing.isFetching ? 'Cargando…' : listing.isError ? 'Reintentar' : 'Ver más'}
        </Button>
      )}
    </section>
  )
}

/** Las obras que pueden ser la que se describió. El año ayuda a reconocerlas. */
export function ChatCandidates({ items }: { items: ListingItem[] }) {
  return (
    <ul aria-label="Obras que encajan" className={`${GRID_CLASS} mt-3`}>
      {items.map((item) => (
        <ListingCard key={cardKey(item)} item={item} showYear />
      ))}
    </ul>
  )
}

/** Lo escrito a mano no tiene identificador de catálogo, pero sí ficha. */
function cardKey(item: ListingItem): string {
  return item.external_id ? `${item.type}/${item.external_id}` : `ficha/${item.entry_id}`
}

interface ListingCardProps {
  item: ListingItem
  linkLabel?: string
  showYear?: boolean
}

function ListingCard({ item, linkLabel = 'En tu lista', showYear = false }: ListingCardProps) {
  const { toast } = useToast()
  const createEntry = useCreateEntry({
    onError: (error) =>
      toast({
        variant: 'destructive',
        title: `No se ha podido añadir «${item.title}»`,
        description: getApiErrorMessage(error),
      }),
  })
  const entryId = item.entry_id ?? createEntry.data?.id

  return (
    <li className="flex min-w-0 flex-col">
      <EntryCover coverImage={item.cover_url} className="w-full" />
      <span className="mt-1.5 line-clamp-2 break-words text-[13px] font-semibold leading-tight">
        {item.title}
      </span>
      {showYear && item.year != null && (
        <span className="mt-0.5 text-xs text-muted-foreground">{item.year}</span>
      )}
      {item.rating != null ? (
        <span className="mt-0.5 text-xs text-muted-foreground">
          Tu nota: {formatScore(item.rating)}
        </span>
      ) : (
        item.score != null && (
          <span className="mt-0.5 text-xs text-muted-foreground">
            <span className="sr-only">Nota: </span>
            {formatScore(item.score)}
          </span>
        )
      )}
      <div className="mt-auto flex">
        {entryId ? (
          <Link
            to={`/entries/${entryId}`}
            aria-label={`${linkLabel}: abrir tu ficha de ${item.title}`}
            className={`${ACTION_CLASS} text-success underline`}
          >
            {linkLabel}
          </Link>
        ) : (
          <button
            type="button"
            aria-label={`Añadir ${item.title}`}
            disabled={createEntry.isPending}
            onClick={() => createEntry.mutate(listingToEntry(item))}
            className={`${ACTION_CLASS} text-primary hover:underline disabled:opacity-60`}
          >
            {createEntry.isPending ? 'Añadiendo…' : 'Añadir'}
          </button>
        )}
      </div>
    </li>
  )
}

function ListingSkeleton() {
  return (
    <SkeletonScreen label="Cargando el listado…" className={GRID_CLASS}>
      {Array.from({ length: PAGE_SIZE }, (_, index) => (
        <div key={index}>
          <Skeleton className="aspect-[2/3]" />
          <Skeleton className="mt-1.5 h-4 w-4/5" />
          <Skeleton className="mb-3 mt-4 h-4 w-1/2" />
        </div>
      ))}
    </SkeletonScreen>
  )
}
