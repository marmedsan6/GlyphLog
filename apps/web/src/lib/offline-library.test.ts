import { QueryClient } from '@tanstack/react-query'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { clearAccessToken, setAccessToken } from '@/lib/auth-token'
import { idbDelete, idbGet, idbSet } from '@/lib/idb-store'
import { keepOfflineLibrary, readOfflineLibrary } from '@/lib/offline-library'
import { getEntries } from '@/services/entry.service'

vi.mock('@/lib/idb-store', () => ({ idbGet: vi.fn(), idbSet: vi.fn(), idbDelete: vi.fn() }))
vi.mock('@/services/entry.service')

const DAY = 24 * 60 * 60 * 1000

function signIn(account: string): void {
  setAccessToken(`cabecera.${btoa(JSON.stringify({ sub: account }))}.firma`)
}

function page(ids: string[], totalPages = 1) {
  return { entries: ids.map((id) => ({ id })), total_pages: totalPages } as never
}

describe('copia de la biblioteca sin conexión', () => {
  let keeper: ReturnType<typeof keepOfflineLibrary>
  let client: QueryClient

  beforeEach(() => {
    vi.useFakeTimers()
    vi.resetAllMocks()
    vi.mocked(idbGet).mockResolvedValue(null)
    signIn('ana')
    client = new QueryClient()
    keeper = keepOfflineLibrary(client)
  })

  afterEach(() => {
    keeper.stop()
    clearAccessToken()
    vi.useRealTimers()
  })

  it('guarda todas las páginas, sin repetidos y a nombre de la cuenta', async () => {
    vi.mocked(getEntries)
      .mockResolvedValueOnce(page(['a', 'b'], 2))
      .mockResolvedValueOnce(page(['b', 'c'], 2))
    keeper.refresh()
    await vi.advanceTimersByTimeAsync(1000)

    expect(getEntries).toHaveBeenCalledTimes(2)
    expect(idbSet).toHaveBeenCalledTimes(1)
    expect(idbSet).toHaveBeenCalledWith('offline-library', {
      account: 'ana',
      savedAt: Date.now(),
      entries: [{ id: 'a' }, { id: 'b' }, { id: 'c' }],
    })
  })

  it('se actualiza una vez cuando cambia la biblioteca y no con otras consultas', async () => {
    vi.mocked(getEntries).mockResolvedValue(page(['a']))
    client.setQueryData(['profile'], {})
    await vi.advanceTimersByTimeAsync(1000)
    expect(getEntries).not.toHaveBeenCalled()

    client.setQueryData(['entry', 'a'], {})
    client.setQueryData(['entries', 'watching'], {})
    await vi.advanceTimersByTimeAsync(1000)
    expect(getEntries).toHaveBeenCalledTimes(1)
  })

  it('no guarda nada si la sesión se cierra mientras llega', async () => {
    vi.mocked(getEntries).mockImplementation(async () => {
      clearAccessToken()
      return page(['a'])
    })
    keeper.refresh()
    await vi.advanceTimersByTimeAsync(1000)
    expect(idbSet).not.toHaveBeenCalled()
  })

  it('borra la copia de otra cuenta aunque no pueda traer la nueva', async () => {
    vi.mocked(idbGet).mockResolvedValue({ account: 'eva', savedAt: Date.now(), entries: [] })
    vi.mocked(getEntries).mockRejectedValue(new Error('sin red'))
    keeper.refresh()
    await vi.advanceTimersByTimeAsync(1000)
    expect(idbDelete).toHaveBeenCalledWith('offline-library')
    expect(idbSet).not.toHaveBeenCalled()
  })

  it('devuelve la copia hasta los 30 días y después la borra', async () => {
    const saved = { account: 'ana', savedAt: Date.now() - 29 * DAY, entries: [] }
    vi.mocked(idbGet).mockResolvedValue(saved)
    await expect(readOfflineLibrary()).resolves.toEqual({ savedAt: saved.savedAt, entries: [] })

    vi.mocked(idbGet).mockResolvedValue({ ...saved, savedAt: Date.now() - 31 * DAY })
    await expect(readOfflineLibrary()).resolves.toBeNull()
    expect(idbDelete).toHaveBeenCalledWith('offline-library')
  })
})
