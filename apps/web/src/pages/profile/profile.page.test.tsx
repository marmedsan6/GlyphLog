import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { expect, it, vi } from 'vitest'
import { ProfilePage } from './profile.page'

const config = vi.hoisted(() => ({ supportGithubUrl: '' }))
vi.mock('@/lib/env', () => ({ env: config }))
vi.mock('@/hooks/useProfile', () => ({
  useProfile: () => ({ data: { email: 'perfil@example.com' } }),
  useUpdateProfile: () => ({}),
  useUploadAvatar: () => ({}),
  useDeleteAvatar: () => ({}),
}))
vi.mock('./simkl-card', () => ({ SimklCard: () => null }))
vi.mock('./sessions-card', () => ({ SessionsCard: () => null }))
vi.mock('./account-data-card', () => ({ AccountDataCard: () => null }))
vi.mock('@/components/shared/device-manager', () => ({ DeviceManager: () => null }))
vi.mock('@/components/shared/interest-switches', () => ({ InterestSwitches: () => null }))

it.each(['', 'https://github.com/sponsors/glyphlog'])(
  'Perfil solo enlaza la página de apoyo si hay una vía configurada (%s)',
  (url) => {
    config.supportGithubUrl = url
    render(
      <MemoryRouter>
        <ProfilePage />
      </MemoryRouter>
    )
    expect(screen.getByRole('heading', { name: 'Mi perfil' })).toBeInTheDocument()
    const link = screen.queryByRole('link', { name: 'Apoyar GlyphLog' })
    if (url) expect(link).toHaveAttribute('href', '/support')
    else expect(link).not.toBeInTheDocument()
  }
)
