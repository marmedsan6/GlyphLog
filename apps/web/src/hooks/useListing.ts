import { useInfiniteQuery } from '@tanstack/react-query'
import { getListing, type ListingQuery } from '@/services/ai.service'

export const LISTING_QUERY_KEY = 'listing'

export function useListing(query: ListingQuery) {
  return useInfiniteQuery({
    queryKey: [LISTING_QUERY_KEY, query],
    queryFn: ({ pageParam }) => getListing(query, pageParam),
    initialPageParam: 1,
    getNextPageParam: (last) => (last.has_more ? last.page + 1 : undefined),
    // La colección cambia al editar una ficha; el catálogo, no.
    staleTime: query.source === 'collection' ? 0 : 5 * 60 * 1000,
  })
}
