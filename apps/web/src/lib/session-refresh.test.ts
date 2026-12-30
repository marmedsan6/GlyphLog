import { AxiosError, type AxiosResponse } from 'axios'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { clearAccessToken, getAccessToken } from '@/lib/auth-token'
import { renewAccessToken, restoreSession } from '@/lib/session-refresh'

// `vi.mock` se eleva, así que el doble tiene que existir antes.
const mocks = vi.hoisted(() => ({ refreshAccessToken: vi.fn() }))

vi.mock('@/services/auth.service', () => ({ refreshAccessToken: mocks.refreshAccessToken }))

describe('renovación silenciosa', () => {
  afterEach(() => {
    clearAccessToken()
    vi.clearAllMocks()
  })

  it('guarda el token nuevo en memoria', async () => {
    mocks.refreshAccessToken.mockResolvedValue('nuevo')
    await expect(renewAccessToken()).resolves.toBe('nuevo')
    expect(getAccessToken()).toBe('nuevo')
  })

  it('dos peticiones a la vez comparten una sola llamada al servidor', async () => {
    // El servidor rota el token en cada uso: pedirlo dos veces a la vez cerraría
    // la sesión por reutilización.
    let resolve: (token: string) => void = () => undefined
    mocks.refreshAccessToken.mockReturnValue(
      new Promise<string>((done) => {
        resolve = done
      })
    )

    const one = renewAccessToken()
    const two = renewAccessToken()
    resolve('unico')

    await expect(Promise.all([one, two])).resolves.toEqual(['unico', 'unico'])
    expect(mocks.refreshAccessToken).toHaveBeenCalledTimes(1)
  })

  it('vuelve a preguntar en la siguiente renovación', async () => {
    mocks.refreshAccessToken.mockResolvedValue('uno')
    await renewAccessToken()
    mocks.refreshAccessToken.mockResolvedValue('dos')
    await expect(renewAccessToken()).resolves.toBe('dos')
    expect(mocks.refreshAccessToken).toHaveBeenCalledTimes(2)
  })

  it('al arrancar devuelve el token si hay cookie de sesión', async () => {
    mocks.refreshAccessToken.mockResolvedValue('restaurado')
    await expect(restoreSession()).resolves.toEqual({ state: 'open', token: 'restaurado' })
  })

  it.each([
    ['closed', 401],
    ['unreachable', 502],
    ['unreachable', undefined],
  ])('al arrancar distingue la sesión cerrada del servidor caído: %s (%s)', async (state, status) => {
    const response = status ? ({ status } as AxiosResponse) : undefined
    mocks.refreshAccessToken.mockRejectedValue(
      new AxiosError('fallo', undefined, undefined, undefined, response)
    )
    await expect(restoreSession()).resolves.toEqual({ state })
    expect(getAccessToken()).toBeNull()
  })
})
