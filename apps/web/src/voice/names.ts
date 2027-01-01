import type { QueryClient } from '@tanstack/react-query'
import { DISCOVER_QUERY_KEY } from '@/hooks/useDiscover'
import { getAnimeSeason } from '@/services/discover.service'
import { getEntries } from '@/services/entry.service'

// El motor usa 32 como mucho, contando solo los que llevan alguna palabra poco común.
const MAX_NAMES = 32
const FROM_COLLECTION = 20
const STALE_TIME = 5 * 60_000
/** Lo dicho espera a los títulos: si la red va lenta, se transcribe sin ellos. */
const TIMEOUT = 2000

/** Títulos que es probable que se digan: los últimos tocados y los populares de la temporada. */
export async function likelyNames(client: QueryClient): Promise<string[]> {
  const collection = client
    .fetchQuery({
      // Fuera de las claves de la colección, que se guardan en disco y se editan al vuelo.
      queryKey: ['voice-names'],
      queryFn: () =>
        getEntries({ sort_by: 'updated_at', sort_order: 'desc', limit: FROM_COLLECTION }),
      staleTime: STALE_TIME,
    })
    .then((page) => page.entries.map((entry) => entry.title))
  const season = client
    .fetchQuery({
      queryKey: [DISCOVER_QUERY_KEY, 'anime-season', 'current'],
      queryFn: () => getAnimeSeason('current'),
      staleTime: STALE_TIME,
    })
    .then((page) => page.items.map((item) => item.title))

  const names = await Promise.all([collection, season].map(orNothing))
  return [...new Set(names.flat())].slice(0, MAX_NAMES)
}

function orNothing(names: Promise<string[]>): Promise<string[]> {
  return Promise.race([
    names.catch(() => []),
    new Promise<string[]>((resolve) => setTimeout(() => resolve([]), TIMEOUT)),
  ])
}
