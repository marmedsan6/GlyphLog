import type { QueryClient } from '@tanstack/react-query'
import { getAccountId } from '@/lib/auth-token'
import { idbDelete, idbGet, idbSet } from '@/lib/idb-store'
import { getEntries } from '@/services/entry.service'
import type { EntryListItem } from '@/types'

// Copia de la biblioteca entera para abrir la app sin red (ADR-035).
//
// La caché de consultas (query-persist.ts) no sirve para esto: solo tiene las páginas
// que se hayan visto. Esta copia se vuelve a pedir cuando la biblioteca cambia.

const STORAGE_KEY = 'offline-library'
const PAGE_SIZE = 100
const MAX_AGE = 1000 * 60 * 60 * 24 * 30
const DEBOUNCE = 1000
const LIBRARY_QUERIES = new Set<unknown>(['entries', 'entry'])

interface StoredLibrary {
  /** Cuenta de la que son los datos. */
  account: string
  savedAt: number
  entries: EntryListItem[]
}

export type OfflineLibrary = Pick<StoredLibrary, 'savedAt' | 'entries'>

async function fetchLibrary(): Promise<EntryListItem[]> {
  // Por id: si algo cambia entre dos páginas, una entrada puede venir repetida.
  const entries = new Map<string, EntryListItem>()
  let page = 1
  let totalPages: number
  do {
    const response = await getEntries({
      page,
      limit: PAGE_SIZE,
      sort_by: 'created_at',
      sort_order: 'asc',
    })
    for (const entry of response.entries) entries.set(entry.id, entry)
    totalPages = response.total_pages
    page += 1
  } while (page <= totalPages)
  return [...entries.values()]
}

async function saveLibrary(): Promise<void> {
  const account = getAccountId()
  if (!account) return
  try {
    const previous = await idbGet<StoredLibrary>(STORAGE_KEY)
    if (previous && previous.account !== account) await idbDelete(STORAGE_KEY)
    const entries = await fetchLibrary()
    // La sesión pudo cerrarse mientras llegaban las páginas.
    if (getAccountId() !== account) return
    await idbSet(STORAGE_KEY, { account, savedAt: Date.now(), entries } satisfies StoredLibrary)
  } catch {
    // Se queda la copia que hubiera: es mejor que ninguna.
  }
}

let ignoringChanges = false

/**
 * Cambia la caché sin volver a descargar la copia. Es para lo que la copia no enseña, como el
 * corazón: pedir la biblioteca entera por cada uno serían decenas de peticiones. La caché avisa
 * de sus cambios en el acto, así que basta con no escuchar mientras dura `change`.
 */
export function withoutOfflineRefresh(change: () => void): void {
  ignoringChanges = true
  try {
    change()
  } finally {
    ignoringChanges = false
  }
}

/** Mantiene la copia al día. Devuelve cómo parar y una forma de pedirla ya. */
export function keepOfflineLibrary(client: QueryClient): { refresh: () => void; stop: () => void } {
  let timer: ReturnType<typeof setTimeout> | undefined
  let queue = Promise.resolve()

  const refresh = (): void => {
    clearTimeout(timer)
    timer = setTimeout(() => {
      queue = queue.then(saveLibrary)
    }, DEBOUNCE)
  }

  const unsubscribe = client.getQueryCache().subscribe((event) => {
    if (
      ignoringChanges ||
      event.type !== 'updated' ||
      !LIBRARY_QUERIES.has(event.query.queryKey[0])
    )
      return
    if (event.action.type === 'success' || event.action.type === 'invalidate') refresh()
  })

  return {
    refresh,
    stop: () => {
      clearTimeout(timer)
      unsubscribe()
    },
  }
}

/**
 * Lee la copia sin comprobar la sesión, porque sin red no se puede. Por eso se borra en
 * cuanto se sabe que la sesión está cerrada, y por eso caduca.
 */
export async function readOfflineLibrary(): Promise<OfflineLibrary | null> {
  try {
    const saved = await idbGet<StoredLibrary>(STORAGE_KEY)
    if (!saved) return null
    if (Date.now() - saved.savedAt > MAX_AGE) {
      await idbDelete(STORAGE_KEY)
      return null
    }
    return { savedAt: saved.savedAt, entries: saved.entries }
  } catch {
    return null
  }
}

export async function clearOfflineLibrary(): Promise<void> {
  await idbDelete(STORAGE_KEY).catch(() => undefined)
}
