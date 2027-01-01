import { useQuery } from '@tanstack/react-query'
import {
  getAnimeSeason,
  getDiscoverGames,
  getDiscoverManga,
  getReleases,
} from '@/services/discover.service'
import type { GameWindow, MangaList, ReleaseType, SeasonPeriod } from '@/types/discover'

export const DISCOVER_QUERY_KEY = 'discover'

// El servidor responde con `Cache-Control: max-age=300`; no tiene sentido pedirlo
// antes desde la misma pestaña.
const DISCOVER_STALE_TIME = 5 * 60 * 1000

export function useAnimeSeason(period: SeasonPeriod) {
  return useQuery({
    queryKey: [DISCOVER_QUERY_KEY, 'anime-season', period],
    queryFn: () => getAnimeSeason(period),
    staleTime: DISCOVER_STALE_TIME,
  })
}

export function useDiscoverManga(list: MangaList) {
  return useQuery({
    queryKey: [DISCOVER_QUERY_KEY, 'manga', list],
    queryFn: () => getDiscoverManga(list),
    staleTime: DISCOVER_STALE_TIME,
  })
}

export function useDiscoverGames(window: GameWindow) {
  return useQuery({
    queryKey: [DISCOVER_QUERY_KEY, 'games', window],
    queryFn: () => getDiscoverGames(window),
    staleTime: DISCOVER_STALE_TIME,
  })
}

export function useReleases(type: ReleaseType, period: SeasonPeriod) {
  return useQuery({
    queryKey: [DISCOVER_QUERY_KEY, 'releases', type, period],
    queryFn: () => getReleases(type, period),
    staleTime: DISCOVER_STALE_TIME,
  })
}
