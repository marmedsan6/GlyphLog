import { useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { deleteEntry, updateEntry } from '@/services/entry.service'
import { runLimited } from '@/utils/run-limited'
import { getSaveErrorMessage } from '@/utils/api-errors'
import type { EntryStatus, EntryType } from '@/types'
import { invalidateEntryData } from './invalidate-entry-data'
import { useEntrySaver } from './useEntrySaver'

const CONCURRENCY = 4

export interface SelectedEntry {
  type?: EntryType
  id: string
  title: string
  status: EntryStatus
}

export interface BulkFailure {
  item: SelectedEntry
  message: string
}

// Cambios en varias entradas. No hay endpoint masivo: una petición por entrada, con
// concurrencia limitada, y las que fallan se devuelven para dejarlas seleccionadas.
export function useBulkActions() {
  const queryClient = useQueryClient()
  const saver = useEntrySaver()
  const [isRunning, setIsRunning] = useState(false)

  async function run(
    items: SelectedEntry[],
    task: (item: SelectedEntry) => Promise<unknown>
  ): Promise<BulkFailure[]> {
    setIsRunning(true)
    try {
      const failures = await runLimited(items, CONCURRENCY, async (item) => {
        // Nada en paralelo con un guardado pendiente de la misma entrada.
        await saver.whenIdle(item.id)
        await task(item)
        queryClient.removeQueries({ queryKey: ['entry', item.id] })
      })
      await invalidateEntryData(queryClient)
      return failures.map(({ item, error }) => ({ item, message: getSaveErrorMessage(error) }))
    } finally {
      setIsRunning(false)
    }
  }

  return {
    isRunning,
    setStatus: (items: SelectedEntry[], status: (item: SelectedEntry) => EntryStatus) =>
      run(items, (item) => updateEntry(item.id, { status: status(item) })),
    remove: (items: SelectedEntry[]) =>
      run(items, async (item) => {
        await deleteEntry(item.id)
        saver.forget(item.id)
      }),
  }
}
