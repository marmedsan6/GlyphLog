import type { EntryType } from '@/types'

import { getTypeLabel } from '@/utils/entry-labels'

// El tipo no es una excepción: es un dato normal de cada entrada, así que va como
// etiqueta de texto. Las insignias de color se reservan para lo que se sale de lo
// esperado (un fallo de sincronización, algo revocado, algo pendiente).
// En series y películas lleva el año: hay más de una «Dune».
export function TypeTag({ type, year }: { type: EntryType; year?: number | null }) {
  const showYear = year != null && (type === 'series' || type === 'movie')
  return (
    <span className="text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
      {type === 'game' ? 'Juego' : getTypeLabel(type)}
      {showYear && ` · ${year}`}
    </span>
  )
}
