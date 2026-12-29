import { Badge } from '@/components/ui/badge'
import type { EntryType } from '@/types'

const SHORT_TYPE_LABELS: Record<EntryType, string> = {
  anime: 'Anime',
  manga: 'Manga',
  game: 'Juego',
}

export function TypeTag({ type }: { type: EntryType }) {
  return (
    <Badge variant={type} className="rounded-[2px] px-1.5 py-0 text-[11px] font-semibold">
      {SHORT_TYPE_LABELS[type]}
    </Badge>
  )
}
