import { StrictMode } from 'react'
import { AxiosError, type AxiosResponse } from 'axios'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, MemoryRouter, RouterProvider } from 'react-router-dom'
import { confirmEmail } from '@/services/account.service'
import { ConfirmEmailPage } from './confirm-email.page'

vi.mock('@/services/account.service')

function renderPage(path: string) {
  render(
    <StrictMode>
      <MemoryRouter initialEntries={[path]}>
        <ConfirmEmailPage />
      </MemoryRouter>
    </StrictMode>
  )
}

const refused = (status: number, data: object) =>
  new AxiosError('x', undefined, undefined, undefined, { status, data } as AxiosResponse)

describe('ConfirmEmailPage', () => {
  beforeEach(() => vi.mocked(confirmEmail).mockReset())

  it('gasta el enlace una sola vez al abrirlo', async () => {
    vi.mocked(confirmEmail).mockResolvedValue()
    renderPage('/confirm-email#token=abc')
    expect(await screen.findByText('Correo confirmado')).toBeInTheDocument()
    expect(vi.mocked(confirmEmail).mock.calls).toEqual([['abc']])
  })

  it('distingue un enlace caducado de un fallo que se puede repetir', async () => {
    vi.mocked(confirmEmail)
      .mockRejectedValueOnce(refused(503, { detail: 'Ahora no se puede' }))
      .mockRejectedValueOnce(refused(400, { code: 'link_invalid' }))
    renderPage('/confirm-email#token=abc')
    expect(await screen.findByText('Ahora no se puede')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Reintentar' }))
    expect(await screen.findByText('Enlace caducado')).toBeInTheDocument()
  })

  it('atiende otro enlace que llega con la página ya abierta', async () => {
    vi.mocked(confirmEmail)
      .mockRejectedValueOnce(refused(400, { code: 'link_invalid' }))
      .mockResolvedValueOnce()
    const router = createMemoryRouter([{ path: '/confirm-email', element: <ConfirmEmailPage /> }], {
      initialEntries: ['/confirm-email#token=viejo'],
    })
    render(<RouterProvider router={router} />)
    expect(await screen.findByText('Enlace caducado')).toBeInTheDocument()

    await act(() => router.navigate('/confirm-email#token=nuevo'))
    expect(await screen.findByText('Correo confirmado')).toBeInTheDocument()
    expect(vi.mocked(confirmEmail).mock.calls).toEqual([['viejo'], ['nuevo']])
    expect(router.state.location.hash).toBe('')
  })

  it('sin token no llama a la API', () => {
    renderPage('/confirm-email')
    expect(screen.getByText('Enlace caducado')).toBeInTheDocument()
    expect(confirmEmail).not.toHaveBeenCalled()
  })
})
