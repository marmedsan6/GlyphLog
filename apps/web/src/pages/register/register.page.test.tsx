import { describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { RegisterPage } from './register.page'
import * as authService from '@/services/auth.service'

vi.mock('@/services/auth.service')
vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ isAuthenticated: false, login: vi.fn(), logout: vi.fn() }),
}))
vi.mock('@/lib/env', () => ({
  env: { apiUrl: 'http://localhost:8000/api/v1', apiBaseUrl: '', googleClientId: '' },
}))

describe('RegisterPage', () => {
  it('shows the recovery code before landing on the homepage', async () => {
    vi.mocked(authService.registerUser).mockResolvedValue({
      access_token: 'token',
      token_type: 'bearer',
      recovery_code: 'NNNN-VVVV',
    } as never)
    const user = userEvent.setup()
    render(
      <MemoryRouter initialEntries={['/register']}>
        <Routes>
          <Route path="/register" element={<RegisterPage />} />
          <Route path="/" element={<p>Portada</p>} />
          <Route path="/collection" element={<p>Colección</p>} />
        </Routes>
      </MemoryRouter>
    )

    await user.type(screen.getByLabelText('Email'), 'ana@example.com')
    await user.type(screen.getByLabelText('Contraseña'), 'secreto123')
    await user.type(screen.getByLabelText('Confirmar contraseña'), 'secreto123')
    await user.click(screen.getByRole('button', { name: 'Crear cuenta' }))

    expect(await screen.findByTestId('recovery-code')).toHaveTextContent('NNNN-VVVV')
    const enter = screen.getByRole('button', { name: 'Entrar en GlyphLog' })
    expect(enter).toBeDisabled()
    await user.click(screen.getByLabelText('Lo he guardado'))
    await user.click(enter)
    expect(await screen.findByText('Portada')).toBeInTheDocument()
  })

  it('avisa de que crear la cuenta acepta las condiciones y las enlaza', () => {
    render(
      <MemoryRouter>
        <RegisterPage />
      </MemoryRouter>
    )

    expect(screen.getByText(/aceptas las condiciones de uso/i)).toBeInTheDocument()
    expect(screen.queryByRole('checkbox')).not.toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Condiciones de uso' })).toHaveAttribute(
      'href',
      '/terms'
    )
    expect(screen.getByRole('link', { name: 'Privacidad' })).toHaveAttribute('href', '/privacy')
  })
})
