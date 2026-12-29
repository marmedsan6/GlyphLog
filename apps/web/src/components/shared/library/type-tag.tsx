import type { EntryType } from '@/types'

const SHORT_TYPE_LABELS: Record<EntryType, string> = {
  anime: 'Anime',
  manga: 'Manga',
  game: 'Juego',
}

// El tipo no es una excepción: es un dato normal de cada entrada, así que va como
// etiqueta de texto. Las insignias de color se reservan para lo que se sale de lo
// esperado (un fallo de sincronización, algo revocado, algo pendiente).
export function TypeTag({ type }: { type: EntryType }) {
  return (
    <span className="text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
      {SHORT_TYPE_LABELS[type]}
    </span>
  )
}
