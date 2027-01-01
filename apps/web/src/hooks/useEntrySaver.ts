import { useEffect, useSyncExternalStore } from 'react'
import { useQueryClient, type InfiniteData, type QueryClient } from '@tanstack/react-query'
import { getEntry, updateEntry, updateEntryOnExit } from '@/services/entry.service'
import { createEntrySaver, registerEntrySaver, type EntrySaver } from '@/lib/entry-saver'
import { notifySaveEvent } from '@/components/shared/save-toasts'
import type { EntryResponse, PaginatedEntryResponse } from '@/types'
import { invalidateEntryData } from './invalidate-entry-data'
import { ENTRIES_QUERY_KEY } from './useEntries'

const savers = new WeakMap<QueryClient, EntrySaver>()

function cachedFavorite(queryClient: QueryClient, id: string): boolean | undefined {
  const detail = queryClient.getQueryData<EntryResponse>(['entry', id])
  if (detail) return detail.is_favorite
  return queryClient
    .getQueriesData<InfiniteData<PaginatedEntryResponse>>({ queryKey: [ENTRIES_QUERY_KEY] })
    .flatMap(([, data]) => data?.pages.flatMap((page) => page.entries) ?? [])
    .find((entry) => entry.id === id)?.is_favorite
}

function writeToCache(queryClient: QueryClient, response: EntryResponse): void {
  // El corazón va en otra petición: si la cruza, esta respuesta puede traer el de antes.
  const saved = {
    ...response,
    is_favorite: cachedFavorite(queryClient, response.id) ?? response.is_favorite,
  }
  queryClient.setQueryData(['entry', saved.id], saved)
  queryClient.setQueriesData<InfiniteData<PaginatedEntryResponse>>(
    { queryKey: [ENTRIES_QUERY_KEY] },
    (data) =>
      data && {
        ...data,
        pages: data.pages.map((page) => ({
          ...page,
          entries: page.entries.map((entry) =>
            entry.id === saved.id ? { ...entry, ...saved } : entry
          ),
        })),
      }
  )
}

function getEntrySaver(queryClient: QueryClient): EntrySaver {
  let saver = savers.get(queryClient)
  if (!saver) {
    saver = createEntrySaver({
      save: updateEntry,
      load: getEntry,
      saveOnExit: updateEntryOnExit,
      onServerEntry: (entry, settled) => {
        writeToCache(queryClient, entry)
        if (settled) void invalidateEntryData(queryClient, entry.id)
      },
      notify: (event) => notifySaveEvent(savers.get(queryClient)!, event),
    })
    savers.set(queryClient, saver)
    registerEntrySaver(saver)
  }
  return saver
}

// Devuelve el guardador y vuelve a pintar cuando cambia lo pendiente.
export function useEntrySaver(): EntrySaver {
  const saver = getEntrySaver(useQueryClient())
  useSyncExternalStore(saver.subscribe, saver.getVersion)
  return saver
}

// Guarda el texto a medias de las notas en cuanto se sale de la ficha.
export function useFlushNotesOnLeave(saver: EntrySaver, entryId: string): void {
  useEffect(() => () => saver.flushNotes(entryId), [saver, entryId])
}
