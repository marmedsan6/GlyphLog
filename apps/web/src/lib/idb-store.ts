// Almacén clave-valor mínimo sobre IndexedDB.
//
// ¿Por qué IndexedDB y no localStorage? La caché de consultas puede pasar de los
// 5 MB que admite localStorage, y aquí se guarda una copia de la biblioteca para
// poder abrirla sin cobertura. IndexedDB no tiene ese tope y guarda objetos tal
// cual, sin convertirlos a texto.

const DB_NAME = 'glyphlog'
const STORE = 'kv'
const VERSION = 1

function supportsIndexedDb(): boolean {
  return typeof indexedDB !== 'undefined'
}

function openDatabase(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, VERSION)
    request.onupgradeneeded = () => {
      if (!request.result.objectStoreNames.contains(STORE)) {
        request.result.createObjectStore(STORE)
      }
    }
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error ?? new Error('No se pudo abrir IndexedDB'))
  })
}

async function withStore<T>(
  mode: IDBTransactionMode,
  run: (store: IDBObjectStore) => IDBRequest<T>
): Promise<T | null> {
  if (!supportsIndexedDb()) return null
  const database = await openDatabase()
  try {
    return await new Promise<T | null>((resolve, reject) => {
      const transaction = database.transaction(STORE, mode)
      const request = run(transaction.objectStore(STORE))
      request.onsuccess = () => resolve(request.result)
      request.onerror = () => reject(request.error ?? new Error('Fallo en IndexedDB'))
    })
  } finally {
    database.close()
  }
}

export async function idbGet<T>(key: string): Promise<T | null> {
  const value = await withStore<unknown>('readonly', (store) => store.get(key))
  return (value as T | undefined) ?? null
}

export async function idbSet(key: string, value: unknown): Promise<void> {
  await withStore('readwrite', (store) => store.put(value, key))
}

export async function idbDelete(key: string): Promise<void> {
  await withStore('readwrite', (store) => store.delete(key))
}
