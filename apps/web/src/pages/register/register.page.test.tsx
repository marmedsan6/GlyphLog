import { describe, expect, it, vi } from 'vitest'
import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { RegisterPage } from './register.page'
import { env } from '@/lib/env'
import * as authService from '@/services/auth.service'

vi.mock('@/services/auth.service')
vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ isAuthenticated: false, login: vi.fn(), logout: vi.fn() }),
}))
vi.mock('@/lib/env', () => ({
  env: {
    apiUrl: 'http://localhost:8000/api/v1',
    apiBaseUrl: '',
    googleClientId: '',
    turnstileSiteKey: '',
  },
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

it('bloquea el alta al caducar la prueba y solicita otra tras un error', async () => {
  const renderWidget = vi.fn((_node: HTMLElement, _options: Record<string, unknown>) => 'widget')
  const remove = vi.fn()
  vi.stubGlobal('turnstile', { render: renderWidget, remove })
  Object.assign(env, { turnstileSiteKey: 'fixture' })
  try {
    vi.mocked(authService.registerUser).mockRejectedValueOnce(new Error('sin conexión'))
    const user = userEvent.setup()
    render(
      <MemoryRouter>
        <RegisterPage />
      </MemoryRouter>
    )
    const submit = screen.getByRole('button', { name: 'Crear cuenta' })
    expect(submit).toBeDisabled()
    const options = renderWidget.mock.calls[0][1]
    expect(options.action).toBe('register')
    const solve = options.callback as (value: string) => void
    const expire = options['expired-callback'] as () => void
    act(() => solve('first'))
    expect(submit).toBeEnabled()
    act(expire)
    expect(submit).toBeDisabled()
    act(() => solve('second'))
    await user.type(screen.getByLabelText('Email'), 'ana@example.com')
    await user.type(screen.getByLabelText('Contraseña'), 'secreto123')
    await user.type(screen.getByLabelText('Confirmar contraseña'), 'secreto123')
    await user.click(submit)
    expect(authService.registerUser).toHaveBeenLastCalledWith(
      expect.objectContaining({ captcha_token: 'second' })
    )
    expect(remove).toHaveBeenCalledWith('widget')
    expect(renderWidget).toHaveBeenCalledTimes(2)
    expect(submit).toBeDisabled()
  } finally {
    Object.assign(env, { turnstileSiteKey: '' })
    vi.unstubAllGlobals()
  }
})

it('vuelve a cargar Turnstile al regresar al registro tras un fallo de red', () => {
  Object.assign(env, { turnstileSiteKey: 'fixture' })
  // Happy DOM dispara error al insertar scripts externos. Controlamos ambos eventos.
  const append = document.head.appendChild.bind(document.head)
  const spy = vi.spyOn(document.head, 'appendChild').mockImplementation((node) => {
    if (node instanceof HTMLScriptElement) node.type = 'text/plain'
    return append(node)
  })
  const selector = 'script[src*="challenges.cloudflare.com/turnstile"]'
  const open = () =>
    render(
      <MemoryRouter>
        <RegisterPage />
      </MemoryRouter>
    )
  try {
    const first = open()
    const failed = document.querySelector(selector)
    act(() => {
      failed?.dispatchEvent(new Event('error'))
    })
    expect(screen.getByRole('alert')).toHaveTextContent('Cloudflare')
    first.unmount()
    open()
    const retry = document.querySelector(selector)
    expect(retry).not.toBe(failed)
    const widget = vi.fn(() => 'widget')
    vi.stubGlobal('turnstile', { render: widget, remove: vi.fn() })
    act(() => {
      retry?.dispatchEvent(new Event('load'))
    })
    expect(widget).toHaveBeenCalledOnce()
  } finally {
    spy.mockRestore()
    document.querySelector(selector)?.remove()
    Object.assign(env, { turnstileSiteKey: '' })
    vi.unstubAllGlobals()
  }
})
