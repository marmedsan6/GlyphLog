import { beforeEach, describe, expect, it, vi } from 'vitest'
import { apiClient } from '@/lib/api-client'
import { executeImport, type ParsedEntry } from './import.service'

vi.mock('@/lib/api-client')
const mockPost = vi.mocked(apiClient.post)

const entries = Array.from({ length: 1_100 }, (_, n) => ({ title: `Obra ${n}` }) as ParsedEntry)
const saved = (created: number, skipped = 0) => ({ data: { created, skipped, errors: [] } })

describe('executeImport', () => {
  beforeEach(() => mockPost.mockReset())

  it('guarda una lista larga en tandas de 500 y suma los resultados', async () => {
    mockPost
      .mockResolvedValueOnce(saved(499, 1))
      .mockResolvedValueOnce(saved(500))
      .mockResolvedValueOnce(saved(100))

    expect(await executeImport({ entries })).toEqual({ created: 1_099, skipped: 1, errors: [] })
    const sent = mockPost.mock.calls.map(([, body]) => (body as { entries: unknown[] }).entries)
    expect(sent.map((batch) => batch.length)).toEqual([500, 500, 100])
    expect(sent[2][0]).toEqual(entries[1_000])
  })

  it('si falla una tanda posterior cuenta lo guardado, y si falla la primera falla todo', async () => {
    mockPost
      .mockResolvedValueOnce({
        data: { created: 500, skipped: 0, errors: [{ title: 'Otra', error: 'otro motivo' }] },
      })
      .mockRejectedValueOnce(new Error('sin conexión'))
    const result = await executeImport({ entries })
    expect(result.created).toBe(500)
    expect(result.errors).toHaveLength(601)
    expect(result.errors[0].title).toBe('Obra 500')
    expect(mockPost).toHaveBeenCalledTimes(2)

    mockPost.mockRejectedValueOnce(new Error('sin conexión'))
    await expect(executeImport({ entries })).rejects.toThrow('sin conexión')
  })
})
