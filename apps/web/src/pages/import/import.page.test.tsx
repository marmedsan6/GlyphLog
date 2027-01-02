import { fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router-dom'
import { beforeEach, expect, it, vi } from 'vitest'
import { apiClient } from '@/lib/api-client'
import { ImportPage } from './import.page'

vi.mock('@/lib/api-client')
const mockPost = vi.mocked(apiClient.post)

beforeEach(() => mockPost.mockReset())

it('lo que se pega de la descarga de AniList tampoco lleva los datos de la cuenta', async () => {
  const user = userEvent.setup()
  mockPost.mockResolvedValue({ data: { entries: [], warnings: [] } })
  render(
    <QueryClientProvider client={new QueryClient()}>
      <MemoryRouter>
        <ImportPage />
      </MemoryRouter>
    </QueryClientProvider>
  )
  await user.click(screen.getByText('AniList'))
  await user.click(screen.getByRole('button', { name: 'Continuar' }))
  const box = screen.getByLabelText('O pega el contenido directamente')

  // A medias no se sabe qué lleva: no sale del navegador.
  fireEvent.change(box, { target: { value: '{"user":{"email":"persona@example.com"},"li' } })
  await user.click(screen.getByRole('button', { name: 'Parsear lista' }))
  expect(mockPost).not.toHaveBeenCalled()

  const list = '{"user":{"email":"persona@example.com","score_type":2},"lists":[{"series_id":1}]}'
  fireEvent.change(box, { target: { value: list } })
  await user.click(screen.getByRole('button', { name: 'Parsear lista' }))
  expect(await screen.findByText('Paso 3: Revisa y confirma')).toBeInTheDocument()
  expect(mockPost.mock.calls[0][1]).toEqual({
    source: 'anilist',
    content: '{"user":{"score_type":2},"lists":[{"series_id":1}]}',
  })
})
