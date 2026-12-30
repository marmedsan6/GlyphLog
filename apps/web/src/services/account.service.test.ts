import { AxiosError, type AxiosResponse } from 'axios'
import { describe, expect, it, vi } from 'vitest'
import { apiClient } from '@/lib/api-client'
import { getSaveErrorMessage } from '@/utils/api-errors'
import { exportAccount } from './account.service'

vi.mock('@/lib/api-client', () => ({ apiClient: { get: vi.fn() } }))

describe('exportAccount', () => {
  it('enseña el motivo aunque el error llegue como Blob', async () => {
    const detail = 'Tus datos superan el tamaño máximo de una descarga (60 MB).'
    const response = { status: 422, data: new Blob([JSON.stringify({ detail })]) } as AxiosResponse
    vi.mocked(apiClient.get).mockRejectedValue(
      new AxiosError('422', undefined, undefined, undefined, response)
    )

    const error: unknown = await exportAccount().catch((reason: unknown) => reason)

    expect(getSaveErrorMessage(error)).toBe(detail)
  })
})
