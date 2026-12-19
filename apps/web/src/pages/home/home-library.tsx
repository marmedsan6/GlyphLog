import { useMemo } from 'react'
import { useHomeMe } from '@/hooks/useHome'
import { buildLibraryIndex } from '@/utils/title-match'
import { HomeLibraryContext } from './home-library-context'

interface HomeLibraryProviderProps {
  isAuthenticated: boolean
  children: React.ReactNode
}

// Sin sesión no se pide /home/me (CA-23) y ningún elemento lleva la franja.
export function HomeLibraryProvider({ isAuthenticated, children }: HomeLibraryProviderProps) {
  const { data } = useHomeMe({ enabled: isAuthenticated })
  const index = useMemo(
    () => (isAuthenticated && data ? buildLibraryIndex(data) : null),
    [isAuthenticated, data]
  )

  return <HomeLibraryContext.Provider value={index}>{children}</HomeLibraryContext.Provider>
}
