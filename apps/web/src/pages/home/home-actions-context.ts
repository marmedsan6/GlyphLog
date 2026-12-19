import { createContext, useContext } from 'react'

// Estado compartido por los botones de añadir de la portada: el aviso que aparece
// abajo y qué elementos se han añadido ya en esta visita (para que sigan como
// «Añadido a tu lista» al cambiar de pestaña y volver).

export interface HomeNoticeContent {
  message: string
  link?: { to: string; label: string }
}

export interface HomeActionsValue {
  showNotice: (notice: HomeNoticeContent) => void
  isAdded: (key: string) => boolean
  markAdded: (key: string) => void
}

export const HomeActionsContext = createContext<HomeActionsValue | null>(null)

export function useHomeActions(): HomeActionsValue {
  const value = useContext(HomeActionsContext)
  if (!value) throw new Error('useHomeActions necesita HomeActionsProvider')
  return value
}
