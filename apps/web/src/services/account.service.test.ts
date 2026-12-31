import { AxiosError, type AxiosResponse } from 'axios'
import { describe, expect, it, vi } from 'vitest'
import { apiClient } from '@/lib/api-client'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { exportAccount } from './account.service'

vi.mock('@/lib/api-client', () => ({ apiClient: { get: vi.fn() } }))

describe('exportAccount', () => {
  it('devuelve el archivo si ha llegado hasta el final', async () => {
    const data = new Blob(['{"entries":[],"complete":true}'])
    vi.mocked(apiClient.get).mockResolvedValue({ data })

    expect(await exportAccount()).toBe(data)
  })

  it('no da por bueno un archivo cortado a medias', async () => {
    vi.mocked(apiClient.get).mockResolvedValue({ data: new Blob(['{"entries":[{"id":"1"}']) })

    await expect(exportAccount()).rejects.toThrow('incompleta')
  })

  it('enseña el motivo aunque el error llegue como Blob', async () => {
    const detail = 'El servidor está ocupado. Inténtalo de nuevo en unos segundos.'
    const response = { status: 503, data: new Blob([JSON.stringify({ detail })]) } as AxiosResponse
    vi.mocked(apiClient.get).mockRejectedValue(
      new AxiosError('503', undefined, undefined, undefined, response)
    )

    const error: unknown = await exportAccount().catch((reason: unknown) => reason)

    expect(getSaveErrorMessage(error)).toBe(detail)
  })
})
