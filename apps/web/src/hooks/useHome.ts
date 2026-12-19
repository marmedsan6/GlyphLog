import { useQuery } from '@tanstack/react-query'
import { getHomeForYou, getHomeMe } from '@/services/home.service'

export const HOME_QUERY_KEY = 'home'
export const HOME_ME_QUERY_KEY = [HOME_QUERY_KEY, 'me'] as const

// `enabled` evita cualquier petición a /home/* sin sesión (CA-23).
export function useHomeMe({ enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: HOME_ME_QUERY_KEY,
    queryFn: getHomeMe,
    enabled,
  })
}

export function useHomeForYou() {
  return useQuery({
    queryKey: [HOME_QUERY_KEY, 'for-you'],
    queryFn: getHomeForYou,
  })
}
