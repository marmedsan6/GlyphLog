import { AxiosError, type AxiosResponse } from 'axios'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { recoverWithLink, requestRecoveryLink } from '@/services/account.service'
import { RecoverPage } from './recover.page'

vi.mock('@/services/account.service')

const env = vi.hoisted(() => ({ turnstileSiteKey: '' }))
vi.mock('@/lib/env', () => ({ env }))
vi.mock('@/components/shared/captcha', () => ({
  Captcha: ({ action, onToken }: { action: string; onToken: (token: string) => void }) => (
    <button type="button" onClick={() => onToken(`prueba-${action}`)}>
      Captcha
    </button>
  ),
}))

function renderPage(path = '/recover') {
  render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route path="/recover" element={<RecoverPage />} />
        <Route path="/login" element={<p>Acceso</p>} />
      </Routes>
    </MemoryRouter>
  )
  return userEvent.setup()
}

const refused = (data: object) =>
  new AxiosError('400', undefined, undefined, undefined, { status: 400, data } as AxiosResponse)

async function fillLink(repeated = 'contraseña-nueva') {
  const user = renderPage('/recover#token=abc')
  await user.type(screen.getByLabelText('Contraseña nueva'), 'contraseña-nueva')
  await user.type(screen.getByLabelText('Repite la contraseña nueva'), repeated)
  await user.click(screen.getByRole('button', { name: 'Cambiar contraseña' }))
  return user
}

describe('RecoverPage', () => {
  beforeEach(() => {
    vi.mocked(recoverWithLink).mockReset()
  })

  it('no gasta el enlace si las contraseñas no coinciden', async () => {
    await fillLink('otra-distinta')
    expect(screen.getByRole('alert')).toHaveTextContent('Las contraseñas no coinciden')
    expect(recoverWithLink).not.toHaveBeenCalled()
  })

  it('pide el enlace con el captcha resuelto, y otra vez si falla', async () => {
    env.turnstileSiteKey = 'sitio'
    vi.mocked(requestRecoveryLink).mockRejectedValueOnce(refused({ detail: 'Espera un poco' }))
    vi.mocked(requestRecoveryLink).mockResolvedValueOnce()
    const user = renderPage()
    await user.type(screen.getByLabelText('Email'), 'ana@example.com')
    const send = screen.getByRole('button', { name: 'Enviarme un enlace' })
    expect(send).toBeDisabled()
    await user.click(screen.getByRole('button', { name: 'Captcha' }))
    await user.click(send)
    expect(requestRecoveryLink).toHaveBeenCalledWith({
      email: 'ana@example.com',
      captcha_token: 'prueba-recover',
    })

    expect(await screen.findByRole('alert')).toHaveTextContent('Espera un poco')
    expect(send).toBeDisabled()
    await user.click(screen.getByRole('button', { name: 'Captcha' }))
    await user.click(send)
    expect(await screen.findByText(/Si hay una cuenta con ese correo/)).toBeInTheDocument()
    env.turnstileSiteKey = ''
  })

  it('cambia la contraseña con el enlace y lleva a entrar', async () => {
    vi.mocked(recoverWithLink).mockResolvedValue()
    const user = await fillLink()
    expect(await screen.findByText(/Contraseña cambiada/)).toBeInTheDocument()
    expect(recoverWithLink).toHaveBeenCalledWith({ token: 'abc', new_password: 'contraseña-nueva' })
    await user.click(screen.getByRole('link', { name: 'Ir a iniciar sesión' }))
    expect(screen.getByText('Acceso')).toBeInTheDocument()
  })

  it('con un enlace caducado ofrece pedir otro', async () => {
    vi.mocked(recoverWithLink).mockRejectedValue(refused({ code: 'link_invalid', detail: 'No' }))
    const user = await fillLink()
    expect(await screen.findByText(/Este enlace ya no vale/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Pedir otro enlace' }))
    expect(screen.getByRole('button', { name: 'Enviarme un enlace' })).toBeInTheDocument()
  })
})
