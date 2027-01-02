import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { Toaster } from '@/components/ui/toaster'
import { UserPage } from '@/pages/user/user.page'
import * as community from '@/services/community.service'
import { getProfile, updateProfile } from '@/services/profile.service'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { makeProfile } from '@/test/fixtures/profile'
import { httpError } from '@/test/home-page-harness'
import { ProfilePage } from './profile.page'

vi.mock('@/lib/env', () => ({ env: { apiUrl: '', apiBaseUrl: '' } }))
vi.mock('@/lib/api-client')
vi.mock('@/services/entry.service')
vi.mock('@/services/community.service')
vi.mock('@/services/profile.service')
vi.mock('./settings-tab', () => ({ SettingsTab: () => <p>Ajustes de la cuenta</p> }))

const api = vi.mocked(community)
const person = (username: string) => ({ username, avatar_url: '' })

const nora: community.PublicProfile = {
  ...person('nora_k'),
  relation: 'none',
  activity_visibility: 'friends',
  activity_visible: false,
  favorites: [],
  watching: [],
}

function renderAt(path: string) {
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <Routes>
          <Route path="/profile" element={<ProfilePage />} />
          <Route path="/users/:username" element={<UserPage />} />
        </Routes>
        <Toaster />
      </MemoryRouter>
    </QueryClientProvider>
  )
  return userEvent.setup()
}

beforeEach(() => {
  vi.resetAllMocks()
  vi.mocked(getProfile).mockResolvedValue(makeProfile({ email_verified: true }))
  api.getFriends.mockResolvedValue({ incoming: [], friends: [], outgoing: [], blocked: [] })
})

describe('Amigos', () => {
  it('enseña cada grupo y sus acciones', async () => {
    api.getFriends.mockResolvedValue({
      incoming: [{ ...person('nora_k'), common_works: 12 }],
      friends: [{ ...person('dani'), activity: { type: 'game', title: 'Hollow Knight' } }],
      outgoing: [person('marta')],
      blocked: [person('spam')],
    })
    const user = renderAt('/profile')
    expect(await screen.findByRole('tab', { name: 'Amigos (1)' })).toBeInTheDocument()
    expect(screen.getByText('12 obras en común')).toBeInTheDocument()
    expect(screen.getByRole('link', { name: /dani/ })).toHaveTextContent('Jugando a Hollow Knight')
    expect(screen.queryByRole('link', { name: /spam/ })).not.toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Aceptar a nora_k' }))
    expect(api.acceptFriend.mock.calls[0][0]).toBe('nora_k')
    await user.click(screen.getByRole('button', { name: 'Cancelar la solicitud a marta' }))
    expect(api.removeFriend.mock.calls[0][0]).toBe('marta')
    await user.click(screen.getByRole('button', { name: 'Desbloquear a spam' }))
    expect(api.unblockPerson.mock.calls[0][0]).toBe('spam')
  })

  it('envía la solicitud y dice si no existe esa persona', async () => {
    const user = renderAt('/profile')
    const field = await screen.findByRole('textbox', { name: 'Añadir por nombre de usuario' })
    api.requestFriend.mockRejectedValueOnce(httpError(404, 'No hay nadie con ese nombre'))
    await user.type(field, 'nadie{Enter}')
    expect(await screen.findByText('No hay nadie con ese nombre')).toBeInTheDocument()
    expect(field).toHaveValue('nadie')

    api.requestFriend.mockResolvedValueOnce({ status: 'requested' })
    await user.clear(field)
    await user.type(field, 'nora_k{Enter}')
    expect(await screen.findByText('Solicitud enviada a nora_k')).toBeInTheDocument()
    expect(field).toHaveValue('')
  })

  it('una cuenta suspendida no puede pedir amistad', async () => {
    vi.mocked(getProfile).mockResolvedValue(makeProfile({ email_verified: true, suspended: true }))
    renderAt('/profile')
    expect(await screen.findByText('Tu cuenta está suspendida')).toBeInTheDocument()
    expect(screen.queryByRole('textbox')).not.toBeInTheDocument()
  })

  it('los enlaces antiguos a los ajustes abren su pestaña', async () => {
    renderAt('/profile?tab=ajustes')
    expect(await screen.findByText('Ajustes de la cuenta')).toBeInTheDocument()
  })
})

it('cambia quién ve la actividad', async () => {
  api.getPublicProfile.mockResolvedValue({
    ...nora,
    relation: 'self',
    activity_visible: true,
    favorites: [{ title: 'Berserk', type: 'manga', cover_image: null }],
  })
  const user = renderAt('/profile?tab=publico')
  expect(await screen.findByText('Berserk')).toBeInTheDocument()
  await user.selectOptions(screen.getByRole('combobox'), 'Nadie')
  expect(vi.mocked(updateProfile).mock.calls[0][0]).toEqual({ activity_visibility: 'nobody' })
})

describe('Perfil de otra persona', () => {
  it('pide confirmación antes de bloquear', async () => {
    api.getPublicProfile.mockResolvedValue(nora)
    const user = renderAt('/users/nora_k')
    expect(await screen.findByText(/Cuando seáis amigos/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Bloquear' }))
    expect(api.blockPerson).not.toHaveBeenCalled()
    const box = screen.getByRole('group', { name: 'Bloquear a nora_k' })
    await user.click(within(box).getByRole('button', { name: 'Bloquear' }))
    await waitFor(() => expect(api.blockPerson.mock.calls[0][0]).toBe('nora_k'))
    expect(await screen.findByRole('tab', { name: 'Amigos' })).toBeInTheDocument()
  })

  it('no distingue a quien no existe de quien te ha bloqueado', async () => {
    api.getPublicProfile.mockRejectedValue(httpError(404, 'x'))
    renderAt('/users/nadie')
    expect(await screen.findByText('No hay nadie con ese nombre de usuario.')).toBeInTheDocument()
  })
})
