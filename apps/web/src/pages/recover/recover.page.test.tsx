import { AxiosError, type AxiosResponse } from 'axios'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router-dom'
import { recoverAccount } from '@/services/account.service'
import { RecoverPage } from './recover.page'

vi.mock('@/services/account.service')

async function fillForm(repeated = 'contraseña-nueva') {
  const user = userEvent.setup()
  render(
    <MemoryRouter initialEntries={['/recover']}>
      <Routes>
        <Route path="/recover" element={<RecoverPage />} />
        <Route path="/login" element={<p>Acceso</p>} />
      </Routes>
    </MemoryRouter>
  )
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
})
