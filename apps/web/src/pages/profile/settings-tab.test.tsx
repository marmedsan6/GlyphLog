import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { expect, it, vi } from 'vitest'
import { makeProfile } from '@/test/fixtures/profile'
import { SettingsTab } from './settings-tab'

const config = vi.hoisted(() => ({ supportGithubUrl: '' }))
vi.mock('@/lib/env', () => ({ env: config }))
vi.mock('@/hooks/useProfile', () => ({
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
  'Ajustes solo enlaza la página de apoyo si hay una vía configurada (%s)',
  (url) => {
    config.supportGithubUrl = url
    render(
      <MemoryRouter>
        <SettingsTab profile={makeProfile({ has_password: false })} />
      </MemoryRouter>
    )
    expect(screen.getByRole('heading', { name: 'Cuenta' })).toBeInTheDocument()
    const link = screen.queryByRole('link', { name: 'Apoyar GlyphLog' })
    if (url) expect(link).toHaveAttribute('href', '/support')
    else expect(link).not.toBeInTheDocument()
  }
)
