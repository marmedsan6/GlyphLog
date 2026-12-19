import { createContext, useContext } from 'react'
import { isInLibrary, type LibraryIndex, type LibraryRef } from '@/utils/title-match'

// Índice de la biblioteca del usuario para marcar «En tu lista». Es `null` sin sesión,
// mientras carga /home/me o si ha fallado: entonces no se marca nada.
export const HomeLibraryContext = createContext<LibraryIndex | null>(null)

export function useIsInLibrary(ref: LibraryRef): boolean {
  const index = useContext(HomeLibraryContext)
  return index != null && isInLibrary(index, ref)
}
