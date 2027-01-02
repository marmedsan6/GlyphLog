import { AxiosError, type AxiosResponse } from 'axios'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { recoverAccount, recoverWithLink, requestRecoveryLink } from '@/services/account.service'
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

async function fillForm(repeated = 'contraseña-nueva') {
  const user = renderPage()
  await user.click(screen.getByRole('button', { name: 'Tengo un código de recuperación' }))
  await user.type(screen.getByLabelText('Email'), 'ana@example.com')
  await user.type(screen.getByLabelText('Código de recuperación'), 'abcd efgh')
  await user.type(screen.getByLabelText('Contraseña nueva'), 'contraseña-nueva')
  await user.type(screen.getByLabelText('Repite la contraseña nueva'), repeated)
  await user.click(screen.getByRole('button', { name: 'Cambiar contraseña' }))
  return user
}

describe('RecoverPage', () => {
  beforeEach(() => {
    vi.mocked(recoverAccount).mockReset()
  })

  it('enseña el código nuevo y no deja seguir hasta guardarlo', async () => {
    vi.mocked(recoverAccount).mockResolvedValue('NNNN-VVVV')
    const user = await fillForm()

    expect(await screen.findByTestId('recovery-code')).toHaveTextContent('NNNN-VVVV')
    expect(recoverAccount).toHaveBeenCalledWith({
      email: 'ana@example.com',
      recovery_code: 'abcd efgh',
      new_password: 'contraseña-nueva',
    })
    const next = screen.getByRole('button', { name: 'Ir a iniciar sesión' })
    expect(next).toBeDisabled()
    await user.click(screen.getByLabelText('Lo he guardado'))
    await user.click(next)
    expect(screen.getByText('Acceso')).toBeInTheDocument()
  })

  it('muestra la respuesta del servidor si el código no vale', async () => {
    const response = {
      status: 400,
      data: { detail: 'El correo o el código no son correctos' },
    } as AxiosResponse
    vi.mocked(recoverAccount).mockRejectedValue(
      new AxiosError('400', undefined, undefined, undefined, response)
    )
    await fillForm()
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'El correo o el código no son correctos'
    )
  })

  it('no gasta un intento si las contraseñas no coinciden', async () => {
    await fillForm('otra-distinta')
    expect(screen.getByRole('alert')).toHaveTextContent('Las contraseñas no coinciden')
    expect(recoverAccount).not.toHaveBeenCalled()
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

  it('cambia la contraseña con el enlace', async () => {
    vi.mocked(recoverWithLink).mockResolvedValue('NNNN-VVVV')
    const user = renderPage('/recover#token=abc')
    await user.type(screen.getByLabelText('Contraseña nueva'), 'contraseña-nueva')
    await user.type(screen.getByLabelText('Repite la contraseña nueva'), 'contraseña-nueva')
    await user.click(screen.getByRole('button', { name: 'Cambiar contraseña' }))
    expect(await screen.findByTestId('recovery-code')).toHaveTextContent('NNNN-VVVV')
    expect(recoverWithLink).toHaveBeenCalledWith({ token: 'abc', new_password: 'contraseña-nueva' })
  })

  it('con un enlace caducado ofrece pedir otro', async () => {
    vi.mocked(recoverWithLink).mockRejectedValue(refused({ code: 'link_invalid', detail: 'No' }))
    const user = renderPage('/recover#token=viejo')
    await user.type(screen.getByLabelText('Contraseña nueva'), 'contraseña-nueva')
    await user.type(screen.getByLabelText('Repite la contraseña nueva'), 'contraseña-nueva')
    await user.click(screen.getByRole('button', { name: 'Cambiar contraseña' }))
    expect(await screen.findByText(/Este enlace ya no vale/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Pedir otro enlace' }))
    expect(screen.getByRole('button', { name: 'Enviarme un enlace' })).toBeInTheDocument()
  })
})
