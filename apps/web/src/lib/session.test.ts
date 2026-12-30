import { beforeEach, describe, expect, it, vi } from 'vitest'
import { clearSession } from '@/lib/session'

// `vi.mock` se eleva al principio del fichero, así que los dobles tienen que
// crearse dentro de `vi.hoisted` para existir cuando se registra el mock.
const mocks = vi.hoisted(() => ({
  clearAccessToken: vi.fn(),
  closeEntrySavers: vi.fn(),
  queryClientClear: vi.fn(),
  clearPersistedQueryCache: vi.fn(() => Promise.resolve()),
  clearOfflineLibrary: vi.fn(() => Promise.resolve()),
}))

vi.mock('@/lib/auth-token', () => ({ clearAccessToken: mocks.clearAccessToken }))
vi.mock('@/lib/entry-saver', () => ({ closeEntrySavers: mocks.closeEntrySavers }))
vi.mock('@/lib/query-client', () => ({ queryClient: { clear: mocks.queryClientClear } }))
vi.mock('@/lib/query-persist', () => ({
  clearPersistedQueryCache: mocks.clearPersistedQueryCache,
}))

vi.mock('@/lib/offline-library', () => ({ clearOfflineLibrary: mocks.clearOfflineLibrary }))

describe('clearSession', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('vacía el token, los guardados pendientes y las dos cachés', () => {
    clearSession()

    expect(mocks.closeEntrySavers).toHaveBeenCalledOnce()
    expect(mocks.clearAccessToken).toHaveBeenCalledOnce()
    expect(mocks.queryClientClear).toHaveBeenCalledOnce()
    // La copia del dispositivo para leer sin conexión también se borra: si no,
    // el siguiente que abra la app vería la biblioteca del anterior.
    expect(mocks.clearPersistedQueryCache).toHaveBeenCalledOnce()
    expect(mocks.clearOfflineLibrary).toHaveBeenCalledOnce()
  })
})
