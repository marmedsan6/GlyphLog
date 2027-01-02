import { expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import { QueryClientProvider } from '@tanstack/react-query'
import { getProfile, updateProfile } from '@/services/profile.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { InterestSwitches } from './interest-switches'

vi.mock('@/services/profile.service')
vi.mock('@/lib/env', () => ({ env: { apiBaseUrl: '' } }))

it('no deja cambiar nada si el perfil no ha cargado: se perdería lo que estaba apagado', async () => {
  vi.mocked(getProfile).mockRejectedValue(new Error('sin conexión'))
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <InterestSwitches />
    </QueryClientProvider>
  )
  await waitFor(() => expect(getProfile).toHaveBeenCalled())
  const anime = screen.getByRole('switch', { name: 'Anime' })
  expect(anime).toBeDisabled()
  anime.click()
  expect(updateProfile).not.toHaveBeenCalled()
})
