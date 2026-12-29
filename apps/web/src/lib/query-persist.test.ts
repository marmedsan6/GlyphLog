import { QueryClient } from '@tanstack/react-query'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { clearAccessToken, setAccessToken } from '@/lib/auth-token'
import { idbDelete, idbGet, idbSet } from '@/lib/idb-store'
import {
  clearPersistedQueryCache,
  persistQueryCache,
  restoreQueryCache,
} from '@/lib/query-persist'

vi.mock('@/lib/idb-store', () => ({
  idbGet: vi.fn(),
  idbSet: vi.fn(),
  idbDelete: vi.fn(),
}))

const mockedGet = vi.mocked(idbGet)
const mockedSet = vi.mocked(idbSet)
const mockedDelete = vi.mocked(idbDelete)

function newClient(): QueryClient {
  return new QueryClient({ defaultOptions: { queries: { retry: false } } })
}

function signIn(account: string): void {
  setAccessToken(`cabecera.${btoa(JSON.stringify({ sub: account }))}.firma`)
}

describe('query-persist', () => {
  beforeEach(() => {
    signIn('ana')
    vi.useFakeTimers()
    vi.clearAllMocks()
    mockedSet.mockResolvedValue(undefined)
    mockedDelete.mockResolvedValue(undefined)
    mockedGet.mockResolvedValue(null)
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('guarda la biblioteca y deja fuera las conversaciones y los dispositivos', () => {
    const client = newClient()
    const stop = persistQueryCache(client)

    client.setQueryData(['entries', { status: 'watching' }], [{ id: 1 }])
    client.setQueryData(['conversations'], [{ id: 'chat' }])
    client.setQueryData(['devices'], [{ id: 'token' }])
    vi.advanceTimersByTime(1000)

    expect(mockedSet).toHaveBeenCalledTimes(1)
    const [, saved] = mockedSet.mock.calls[0]
    const keys = (saved as { state: { queries: { queryKey: unknown[] }[] } }).state.queries.map(
      (query) => query.queryKey[0]
    )
    expect(keys).toEqual(['entries'])
    stop()
  })

  it('no guarda consultas que no llegaron a cargar', () => {
    const client = newClient()
    const stop = persistQueryCache(client)

    // Una consulta en error no aporta nada sin conexión y no debe persistirse.
    const query = client.getQueryCache().build(client, { queryKey: ['home'] })
    query.setState({ status: 'error', error: new Error('sin red') })
    vi.advanceTimersByTime(1000)

    const [, saved] = mockedSet.mock.calls[0]
    expect((saved as { state: { queries: unknown[] } }).state.queries).toEqual([])
    stop()
  })

  it('recupera la copia guardada dentro del plazo', async () => {
    const client = newClient()
    const other = newClient()
    const stop = persistQueryCache(other)
    other.setQueryData(['entries'], [{ id: 7 }])
    vi.advanceTimersByTime(1000)
    const [, saved] = mockedSet.mock.calls[0]
    stop()

    // La copia guardada lleva su fecha y el estado deshidratado tal cual.
    mockedGet.mockResolvedValue(saved)
    await restoreQueryCache(client)

    expect(client.getQueryData(['entries'])).toEqual([{ id: 7 }])
  })

  it.each([
    ['otra cuenta', () => signIn('eva')],
    ['nadie', clearAccessToken],
  ])('no enseña la copia a %s y la borra', async (_, enter) => {
    const client = newClient()
    const stop = persistQueryCache(client)
    client.setQueryData(['entries'], [{ id: 7 }])
    vi.advanceTimersByTime(1000)
    stop()
    mockedGet.mockResolvedValue(mockedSet.mock.calls[0][1])

    enter()
    const next = newClient()
    await restoreQueryCache(next)

    expect(next.getQueryData(['entries'])).toBeUndefined()
    expect(mockedDelete).toHaveBeenCalled()
  })

  it('sin sesión no guarda nada', () => {
    clearAccessToken()
    const client = newClient()
    const stop = persistQueryCache(client)
    client.setQueryData(['entries'], [{ id: 7 }])
    vi.advanceTimersByTime(1000)
    expect(mockedSet).not.toHaveBeenCalled()
    stop()
  })

  it('tira la copia si tiene más de una semana', async () => {
    const client = newClient()
    mockedGet.mockResolvedValue({ account: 'ana', savedAt: Date.now() - 8 * 24 * 60 * 60 * 1000, state: {} })

    await restoreQueryCache(client)

    expect(mockedDelete).toHaveBeenCalled()
  })

  it('borra la copia al cerrar sesión', async () => {
    await clearPersistedQueryCache()
    expect(mockedDelete).toHaveBeenCalled()
  })
})
