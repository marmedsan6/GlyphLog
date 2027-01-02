import { AxiosError, type AxiosResponse } from 'axios'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { LoginPage } from './login.page'
import * as authService from '@/services/auth.service'

const toast = vi.hoisted(() => vi.fn())
vi.mock('@/hooks/use-toast', () => ({ toast, useToast: () => ({ toast }) }))
vi.mock('@/services/auth.service')
vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ isAuthenticated: false, login: vi.fn(), logout: vi.fn() }),
}))
const env = vi.hoisted(() => ({
  apiUrl: 'http://localhost:8000/api/v1',
  apiBaseUrl: '',
  googleClientId: '',
  turnstileSiteKey: '',
}))
vi.mock('@/lib/env', () => ({ env }))
vi.mock('@/components/shared/captcha', () => ({
  Captcha: ({ action, onToken }: { action: string; onToken: (token: string) => void }) => (
    <button type="button" onClick={() => onToken(`prueba-${action}`)}>
      Captcha
    </button>
  ),
}))

const session = { access_token: 'token', token_type: 'bearer' }

function renderLogin() {
  return render(
    <MemoryRouter initialEntries={['/login']}>
      <Routes>
        <Route path="/login" element={<LoginPage />} />
        <Route path="/profile" element={<p>Perfil</p>} />
        <Route path="/" element={<p>Portada</p>} />
        <Route path="/collection" element={<p>Colección</p>} />
      </Routes>
    </MemoryRouter>
  )
}

describe('LoginPage', () => {
  beforeEach(() => {
    vi.mocked(authService.loginUser).mockResolvedValue(session as never)
    vi.mocked(authService.loginWithGoogle).mockResolvedValue(session as never)
  })

  afterEach(() => {
    window.history.replaceState(null, '', '/')
  })

  it('lands on the homepage after signing in with email', async () => {
    const user = userEvent.setup()
    renderLogin()

    await user.type(screen.getByLabelText('Email'), 'ana@example.com')
    await user.type(screen.getByLabelText('Contraseña'), 'secreto123')
    await user.click(screen.getByRole('button', { name: 'Iniciar sesión' }))

    expect(await screen.findByText('Portada')).toBeInTheDocument()
    expect(screen.queryByText('Colección')).not.toBeInTheDocument()
  })

  it('pide el captcha cuando lo exige la API y lo manda en el siguiente intento', async () => {
    env.turnstileSiteKey = 'sitio'
    const refused = (status: number, data: object) =>
      new AxiosError('x', undefined, undefined, undefined, { status, data } as AxiosResponse)
    vi.mocked(authService.loginUser)
      .mockRejectedValueOnce(refused(401, { detail: 'Email o contraseña incorrectos' }))
      .mockRejectedValueOnce(refused(400, { code: 'captcha_required', detail: 'x' }))
    const user = userEvent.setup()
    renderLogin()
    await user.type(screen.getByLabelText('Email'), 'ana@example.com')
    await user.type(screen.getByLabelText('Contraseña'), 'secreto123')
    const submit = screen.getByRole('button', { name: 'Iniciar sesión' })
    await user.click(submit)
    expect(await screen.findByText('Email o contraseña incorrectos')).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Captcha' })).not.toBeInTheDocument()
    await user.click(submit)
    expect(await screen.findByText(/Para seguir, comprueba que eres una persona/)).toBeVisible()
    expect(submit).toBeDisabled()

    await user.click(screen.getByRole('button', { name: 'Captcha' }))
    await user.click(submit)
    expect(await screen.findByText('Portada')).toBeInTheDocument()
    expect(authService.loginUser).toHaveBeenLastCalledWith({
      email: 'ana@example.com',
      password: 'secreto123',
      captcha_token: 'prueba-login',
    })
    env.turnstileSiteKey = ''
  })

  it('lands on the homepage after coming back from Google', async () => {
    window.history.replaceState(null, '', '/login#id_token=google-token')
    renderLogin()

    expect(await screen.findByText('Portada')).toBeInTheDocument()
    expect(authService.loginWithGoogle).toHaveBeenCalledWith('google-token')
  })

  it('vincula desde el perfil sin cambiar de sesión', async () => {
    sessionStorage.setItem('google-link-state', 'link-test')
    window.history.replaceState(null, '', '/login#id_token=fixture&state=link-test')
    renderLogin()
    expect(await screen.findByText('Perfil')).toBeInTheDocument()
    expect(authService.linkGoogle).toHaveBeenCalledWith('fixture')
    expect(sessionStorage.getItem('google-link-state')).toBeNull()
    expect(window.location.hash).toBe('')
  })

  it('rechaza una respuesta de vinculación de otra pestaña', async () => {
    sessionStorage.setItem('google-link-state', 'link-test')
    window.history.replaceState(null, '', '/login#id_token=other&state=link-other')
    renderLogin()
    expect(await screen.findByText('Perfil')).toBeInTheDocument()
    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: expect.stringMatching(/solicitud de vinculación/) })
    )
    expect(authService.linkGoogle).not.toHaveBeenCalledWith('other')
    expect(authService.loginWithGoogle).not.toHaveBeenCalledWith('other')
  })

  it('muestra en el perfil el motivo del conflicto sin cambiar de cuenta', async () => {
    sessionStorage.setItem('google-link-state', 'link-test')
    window.history.replaceState(null, '', '/login#id_token=conflict&state=link-test')
    vi.mocked(authService.linkGoogle).mockRejectedValueOnce({
      isAxiosError: true,
      response: { status: 409, data: { detail: 'El correo no coincide' } },
    })
    renderLogin()
    expect(await screen.findByText('Perfil')).toBeInTheDocument()
    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ description: 'El correo no coincide' })
    )
    expect(authService.loginWithGoogle).not.toHaveBeenCalledWith('conflict')
  })

  it('vuelve al perfil con aviso al cancelar en Google sin recibir token', async () => {
    sessionStorage.setItem('google-link-state', 'link-test')
    window.history.replaceState(null, '', '/login#error=access_denied&state=link-test')
    renderLogin()
    expect(await screen.findByText('Perfil')).toBeInTheDocument()
    expect(toast).toHaveBeenCalledWith(
      expect.objectContaining({ title: expect.stringMatching(/cancelado/) })
    )
    expect(sessionStorage.getItem('google-link-state')).toBeNull()
    expect(window.location.hash).toBe('')
  })

  it('does not offer password recovery', () => {
    renderLogin()

    expect(screen.queryByText(/olvidaste tu contraseña/i)).not.toBeInTheDocument()
  })

  it('enlaza la privacidad y las condiciones', () => {
    renderLogin()

    expect(screen.getByRole('link', { name: 'Privacidad' })).toHaveAttribute('href', '/privacy')
    expect(screen.getByRole('link', { name: 'Condiciones de uso' })).toHaveAttribute(
      'href',
      '/terms'
    )
  })
})
