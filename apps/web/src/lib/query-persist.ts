import { dehydrate, hydrate, type QueryClient } from '@tanstack/react-query'
import { getAccountId } from '@/lib/auth-token'
import { idbDelete, idbGet, idbSet } from '@/lib/idb-store'

// Copia en el dispositivo de la biblioteca, para que la app abra sin cobertura
// con los últimos datos que se cargaron (RF-4 de SPEC-app-movil.md).
//
// Solo se guardan las consultas de esta lista. Es una lista blanca a propósito:
// si mañana aparece una consulta nueva con datos personales, lo prudente es que
// no se guarde sin que alguien lo decida. Nunca se guardan las conversaciones de
// GlyphAI, los dispositivos emparejados (llevan tokens) ni nada del catálogo
// externo.

const STORAGE_KEY = 'query-cache'
const PERSISTED_QUERIES = new Set([
  'entries',
  'home',
  'entry-details',
  'profile',
  'stats',
  'progress-history',
])

// Una copia de hace una semana ya no sirve para nada y es dato que sobra.
const MAX_AGE = 1000 * 60 * 60 * 24 * 7
const DEBOUNCE = 800

function isPersistable(queryKey: readonly unknown[]): boolean {
  return typeof queryKey[0] === 'string' && PERSISTED_QUERIES.has(queryKey[0])
}

interface PersistedCache {
  /** Cuenta de la que son los datos: nunca se enseñan a otra. */
  account: string
  savedAt: number
  state: ReturnType<typeof dehydrate>
}

/**
 * Lee la copia si es de la cuenta que tiene la sesión abierta; si no, la borra. No basta
 * con vaciarla al cerrar sesión: también se cierra a distancia o desde otra pestaña.
 */
export async function restoreQueryCache(client: QueryClient): Promise<void> {
  try {
    const saved = await idbGet<PersistedCache>(STORAGE_KEY)
    if (!saved) return
    if (saved.account !== getAccountId() || Date.now() - saved.savedAt > MAX_AGE) {
      await idbDelete(STORAGE_KEY)
      return
    }
    hydrate(client, saved.state)
  } catch {
    // Una copia ilegible no puede impedir que la app arranque.
    await idbDelete(STORAGE_KEY).catch(() => undefined)
  }
}

export function persistQueryCache(client: QueryClient): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined

  const save = (): void => {
    const account = getAccountId()
    if (!account) return
    const state = dehydrate(client, {
      shouldDehydrateQuery: (query) =>
        query.state.status === 'success' &&
        isPersistable(query.queryKey) &&
        query.state.data !== undefined,
    })
    void idbSet(STORAGE_KEY, { account, savedAt: Date.now(), state }).catch(() => undefined)
  }

  const unsubscribe = client.getQueryCache().subscribe((event) => {
    if (event.type !== 'updated' && event.type !== 'added') return
    clearTimeout(timer)
    timer = setTimeout(save, DEBOUNCE)
  })

  return () => {
    clearTimeout(timer)
    unsubscribe()
  }
}

export async function clearPersistedQueryCache(): Promise<void> {
  await idbDelete(STORAGE_KEY).catch(() => undefined)
}
