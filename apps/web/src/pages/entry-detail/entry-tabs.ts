import type { EntryDetails, EntryResponse } from '@/types'
import { getEpisodeCount } from '@/utils/entry-details'

export type EntryTab =
  | 'resumen'
  | 'seguimiento'
  | 'episodios'
  | 'duracion'
  | 'datos'
  | 'relacionado'
  | 'historial'
  | 'comentarios'

export const DEFAULT_TAB: EntryTab = 'resumen'

const LABELS: Record<EntryTab, string> = {
  resumen: 'Resumen',
  seguimiento: 'Seguimiento',
  episodios: 'Episodios',
  duracion: 'Duración',
  datos: 'Datos',
  relacionado: 'Relacionado',
  historial: 'Historial',
  comentarios: 'Comentarios',
}

interface TabsInput {
  entry: EntryResponse
  details: EntryDetails | undefined
  loading: boolean
  wide: boolean
  requested: string | null
  commentCount?: number
}

// Una pestaña sin contenido no aparece, salvo la pedida en la dirección mientras se carga.
export function getEntryTabs({
  entry,
  details,
  loading,
  wide,
  requested,
  commentCount = 0,
}: TabsInput) {
  const hasContent: Record<EntryTab, boolean> = {
    resumen: true,
    seguimiento: !wide,
    // Una película tiene un solo episodio: no hace falta rejilla.
    episodios:
      entry.type === 'series'
        ? !!entry.seasons?.length || getEpisodeCount(entry, details) > 0
        : getEpisodeCount(entry, details) > 1,
    duracion: details?.playtime != null,
    datos: true,
    relacionado: !!details?.related?.items.length,
    historial: entry.has_history,
    // Una obra escrita a mano no comparte ficha con nadie.
    comentarios: entry.external_id != null,
  }
  const fromCatalog =
    requested === 'relacionado' ||
    (requested === 'duracion' && entry.type === 'game') ||
    (requested === 'episodios' && (entry.type === 'anime' || entry.type === 'series'))
  const tabs = (Object.keys(LABELS) as EntryTab[])
    .filter((id) => hasContent[id] || (loading && fromCatalog && id === requested))
    .map((id) => ({
      id,
      label: id === 'comentarios' && commentCount > 0 ? `${LABELS[id]} ${commentCount}` : LABELS[id],
    }))
  const active = tabs.find((tab) => tab.id === requested)?.id ?? DEFAULT_TAB
  return { tabs, active }
}
