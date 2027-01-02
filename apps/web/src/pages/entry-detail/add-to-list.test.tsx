import { beforeEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router-dom'
import * as listService from '@/services/list.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { AddToList } from './add-to-list'

vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: 'http://localhost:8000' },
}))
vi.mock('@/services/list.service', async (original) => ({
  ...(await original<typeof listService>()),
  getEntryLists: vi.fn(),
  setListMember: vi.fn(),
}))

const api = vi.mocked(listService)

describe('AddToList', () => {
  beforeEach(() => vi.clearAllMocks())

  it('no pide las listas hasta abrir el menú y marca la elegida sin cerrarlo', async () => {
    api.getEntryLists.mockResolvedValue([
      { id: 'm', name: 'Con Laura', included: false },
      { id: 'n', name: 'Verano', included: true },
    ])
    let finish = (): void => undefined
    api.setListMember.mockReturnValue(new Promise((resolve) => (finish = resolve)))
    render(
      <QueryClientProvider client={createTestQueryClient()}>
        <MemoryRouter>
          <AddToList entryId="a" />
        </MemoryRouter>
      </QueryClientProvider>
    )
    expect(api.getEntryLists).not.toHaveBeenCalled()

    fireEvent.keyDown(screen.getByRole('button', { name: 'Añadir a lista' }), { key: 'Enter' })
    const option = await screen.findByRole('menuitemcheckbox', { name: 'Con Laura' })
    expect(option).toHaveAttribute('aria-checked', 'false')
    expect(screen.getByRole('menuitemcheckbox', { name: 'Verano' })).toBeChecked()
    expect(screen.getByRole('menuitem', { name: 'Nueva lista' })).toHaveAttribute(
      'href',
      '/lists/new'
    )

    fireEvent.click(option)
    await waitFor(() =>
      expect(screen.getByRole('menuitemcheckbox', { name: 'Con Laura' })).toBeChecked()
    )
    expect(api.setListMember).toHaveBeenCalledWith('m', 'a', true)
    api.getEntryLists.mockResolvedValue([
      { id: 'm', name: 'Con Laura', included: true },
      { id: 'n', name: 'Verano', included: true },
    ])
    await act(async () => finish())
    expect(screen.getByRole('menuitemcheckbox', { name: 'Con Laura' })).toBeChecked()
  })
})
