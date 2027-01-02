import { act, renderHook } from '@testing-library/react'
import { QueryClientProvider } from '@tanstack/react-query'
import { expect, it, vi } from 'vitest'
import * as listService from '@/services/list.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { useUpdateList } from './useLists'

vi.mock('@/lib/env', () => ({ env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: '' } }))
vi.mock('@/services/list.service', async (original) => ({
  ...(await original<typeof listService>()),
  updateList: vi.fn(),
}))

it('al editar una lista, «Mis listas» y el menú de la ficha ya tienen el nombre nuevo', async () => {
  const list = { id: 'm', name: 'Antes', kind: 'manual', filters: null, total: 0, covers: [] }
  const saved = { ...list, name: 'Después' } as listService.ListSummary
  vi.mocked(listService.updateList).mockResolvedValue(saved)
  const client = createTestQueryClient()
  const other = { ...list, id: 'n', name: 'Otra' }
  client.setQueryData(['lists', 'all'], [list, other])
  client.setQueryData(['lists', 'entry', 'a'], [{ id: 'm', name: 'Antes', included: true }])

  const { result } = renderHook(() => useUpdateList('m'), {
    wrapper: ({ children }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  })
  await act(async () => void (await result.current.mutateAsync({ name: 'Después' })))

  expect(client.getQueryData(['lists', 'all'])).toEqual([saved, other])
  expect(client.getQueryData(['lists', 'entry', 'a'])).toEqual([
    { id: 'm', name: 'Después', included: true },
  ])
  // Y se vuelven a pedir al abrirlos.
  expect(client.getQueryState(['lists', 'all'])?.isInvalidated).toBe(true)
  expect(client.getQueryState(['lists', 'entry', 'a'])?.isInvalidated).toBe(true)
})
