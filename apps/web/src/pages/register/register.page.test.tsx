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
  it('lands on the homepage after creating the account', async () => {
    vi.mocked(authService.registerUser).mockResolvedValue({
      access_token: 'token',
      token_type: 'bearer',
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

    expect(await screen.findByText('Portada')).toBeInTheDocument()
  })
})
