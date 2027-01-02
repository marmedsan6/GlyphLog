import type { ReactElement } from 'react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import * as account from '@/services/account.service'
import { unlinkGoogle } from '@/services/auth.service'
import { AccountDataCard } from './account-data-card'
import { SecurityCard } from './security-card'
import { SessionsCard } from './sessions-card'

vi.mock('@/services/account.service')
vi.mock('@/services/auth.service')
const logout = vi.hoisted(() => vi.fn())
vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ isAuthenticated: true, login: vi.fn(), logout }),
}))

function renderCard(card: ReactElement) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={['/profile']}>
        <Routes>
          <Route path="/profile" element={card} />
          <Route path="/" element={<p>Portada</p>} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>
  )
  return userEvent.setup()
}

beforeEach(() => vi.resetAllMocks())

const OWNER = { email: 'ana@example.com', emailVerified: true }

describe('SessionsCard', () => {
  it('cierra otra sesión y no ofrece cerrar la propia', async () => {
    const session = { created_at: '2026-12-01T10:00:00Z', last_used_at: '2026-12-02T10:00:00Z' }
    vi.mocked(account.listSessions).mockResolvedValue([
      { ...session, id: 'esta', user_agent: 'Firefox/146.0 (Linux)', current: true },
      { ...session, id: 'otra', user_agent: 'Chrome/143 (Android)', current: false },
    ])
    const user = renderCard(<SessionsCard />)

    const rows = await screen.findAllByRole('listitem')
    expect(within(rows[0]).getByText('Esta sesión')).toBeInTheDocument()
    expect(within(rows[0]).queryByRole('button')).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Cerrar la sesión de Chrome en Android' }))
    expect(vi.mocked(account.revokeSession).mock.calls[0][0]).toBe('otra')
  })
})

describe('SecurityCard', () => {
  it('pide el enlace para confirmar el correo una vez, y no lo ofrece si ya está confirmado', async () => {
    vi.mocked(account.requestEmailConfirmation).mockResolvedValue()
    const user = renderCard(<SecurityCard {...OWNER} emailVerified={false} hasRecoveryCode />)
    expect(screen.getByText(/Sin confirmar/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Enviar enlace' }))
    expect(await screen.findByText('Enlace enviado. Mira también en spam.')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Enviado' })).toBeDisabled()
    cleanup()

    renderCard(<SecurityCard {...OWNER} hasRecoveryCode />)
    expect(screen.getByText('Confirmado')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Enviar enlace' })).not.toBeInTheDocument()
  })

  it('vuelve a mirar el perfil al regresar del correo, hasta que esté confirmado', () => {
    const refresh = vi.spyOn(QueryClient.prototype, 'invalidateQueries')
    renderCard(<SecurityCard {...OWNER} emailVerified={false} hasRecoveryCode />)
    fireEvent.focus(window)
    expect(refresh).toHaveBeenCalledTimes(2)
    cleanup()

    refresh.mockClear()
    renderCard(<SecurityCard {...OWNER} hasRecoveryCode />)
    fireEvent.focus(window)
    expect(refresh).not.toHaveBeenCalled()
    refresh.mockRestore()
  })

  it('desvincula Google solo después de confirmarlo', async () => {
    vi.mocked(unlinkGoogle).mockResolvedValue()
    const user = renderCard(<SecurityCard {...OWNER} googleLinked hasRecoveryCode />)
    await user.click(screen.getByRole('button', { name: 'Desvincular Google' }))
    await user.click(screen.getByRole('button', { name: 'Cancelar' }))
    expect(unlinkGoogle).not.toHaveBeenCalled()
    await user.click(screen.getByRole('button', { name: 'Desvincular Google' }))
    await user.click(screen.getByRole('button', { name: 'Desvincular' }))
    await waitFor(() => expect(unlinkGoogle).toHaveBeenCalledOnce())
  })

  it('avisa a quien no tiene código y se lo enseña al crearlo', async () => {
    vi.mocked(account.renewRecoveryCode).mockResolvedValue('NNNN-VVVV')
    const user = renderCard(<SecurityCard {...OWNER} hasRecoveryCode={false} />)

    expect(screen.getByText(/Aún no tienes código de recuperación/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Crear código de recuperación' }))
    await user.type(screen.getByLabelText('Contraseña actual'), 'secreto123')
    await user.click(screen.getByRole('button', { name: 'Generar código' }))

    expect(await screen.findByTestId('recovery-code')).toHaveTextContent('NNNN-VVVV')
    expect(vi.mocked(account.renewRecoveryCode).mock.calls[0][0]).toBe('secreto123')
    expect(screen.getByRole('button', { name: 'Terminar' })).toBeDisabled()
  })
})

describe('Cambiar la contraseña', () => {
  it('avisa de que el código cambia y enseña el nuevo', async () => {
    vi.mocked(account.changePassword).mockResolvedValue('NNNN-VVVV')
    const user = renderCard(<SecurityCard {...OWNER} hasRecoveryCode />)

    await user.click(screen.getByRole('button', { name: 'Cambiar contraseña' }))
    expect(screen.getByText(/el que tienes dejará de valer/)).toBeInTheDocument()
    await user.type(screen.getByLabelText('Contraseña actual'), 'secreto123')
    await user.type(screen.getByLabelText('Contraseña nueva'), 'secreto456')
    await user.type(screen.getByLabelText('Repite la contraseña nueva'), 'secreto456')
    await user.click(screen.getByRole('button', { name: 'Guardar contraseña' }))

    expect(await screen.findByTestId('recovery-code')).toHaveTextContent('NNNN-VVVV')
    expect(screen.getByRole('status')).toHaveTextContent('el anterior ya no vale')
    await user.click(screen.getByLabelText('Lo he guardado'))
    await user.click(screen.getByRole('button', { name: 'Terminar' }))
    expect(screen.getByRole('button', { name: 'Cambiar contraseña' })).toBeInTheDocument()
  })
})

describe('AccountDataCard', () => {
  async function openDialog() {
    const user = renderCard(<AccountDataCard />)
    await user.click(screen.getByRole('button', { name: 'Borrar mi cuenta' }))
    return { user, confirm: screen.getByRole('button', { name: 'Borrar cuenta' }) }
  }

  it('solo borra la cuenta tras escribir BORRAR y cierra la sesión', async () => {
    vi.mocked(account.deleteAccount).mockResolvedValue()
    const { user, confirm } = await openDialog()

    const field = screen.getByLabelText('Escribe BORRAR para confirmar')
    await user.type(field, 'borrar')
    expect(confirm).toBeDisabled()
    await user.clear(field)
    await user.type(field, 'BORRAR')
    await user.click(confirm)

    expect(await screen.findByText('Portada')).toBeInTheDocument()
    expect(logout).toHaveBeenCalledTimes(1)
  })

  it('si falla, la sesión sigue abierta y se ve el motivo', async () => {
    vi.mocked(account.deleteAccount).mockRejectedValue(new Error('Internal server error'))
    const { user, confirm } = await openDialog()
    await user.type(screen.getByLabelText('Escribe BORRAR para confirmar'), 'BORRAR')
    await user.click(confirm)

    expect(await screen.findByRole('alert')).toHaveTextContent('Internal server error')
    expect(logout).not.toHaveBeenCalled()
  })
})
