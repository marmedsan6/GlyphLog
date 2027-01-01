import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { QueryClientProvider } from '@tanstack/react-query'
import { MemoryRouter } from 'react-router-dom'
import { Toaster } from '@/components/ui/toaster'
import { apiClient } from '@/lib/api-client'
import { createTestQueryClient } from '@/test/create-test-query-client'
import { httpError } from '@/test/home-page-harness'
import { FeedbackPage } from './feedback.page'

vi.mock('@/lib/api-client')
vi.mock('@/services/entry.service')
vi.mock('@/services/profile.service')
// jsdom no decodifica imágenes: aquí basta con que la captura llegue.
vi.mock('@/utils/crop-image', () => ({ fitImage: async (file: File) => file }))
vi.mock('@/lib/env', () => ({ env: { apiBaseUrl: '', appVersion: '2027-01-01T10:00' } }))

const mockPost = vi.mocked(apiClient.post)

function renderPage(entry: { pathname: string; search?: string; state?: unknown }) {
  render(
    <QueryClientProvider client={createTestQueryClient()}>
      <MemoryRouter initialEntries={[entry]}>
        <FeedbackPage />
        <Toaster />
      </MemoryRouter>
    </QueryClientProvider>
  )
}

function sent(): Record<string, FormDataEntryValue> {
  return Object.fromEntries((mockPost.mock.calls[0][1] as FormData).entries())
}

beforeEach(() => {
  mockPost.mockReset()
  mockPost.mockResolvedValue({ data: null })
})

describe('FeedbackPage', () => {
  it('un fallo lleva página, versión y captura', async () => {
    const user = userEvent.setup()
    renderPage({ pathname: '/feedback', search: '?tipo=fallo', state: { from: '/collection' } })
    expect(screen.getByRole('button', { name: 'Algo falla' })).toHaveAttribute(
      'aria-pressed',
      'true'
    )
    const shot = new File(['x'], 'fallo.png', { type: 'image/png' })
    await user.upload(screen.getByLabelText('Captura de pantalla'), shot)
    expect(await screen.findByText('fallo.png')).toBeInTheDocument()
    await user.type(
      screen.getByLabelText('¿Qué estabas haciendo y qué ha pasado?'),
      'No responde'
    )
    await user.click(screen.getByRole('checkbox', { name: /Podéis escribirme/ }))
    await user.click(screen.getByRole('button', { name: 'Enviar' }))

    expect(await screen.findByText('Recibido, gracias.')).toBeInTheDocument()
    expect(mockPost.mock.calls[0][0]).toBe('/feedback')
    const { screenshot, ...fields } = sent()
    expect(fields).toEqual({
      kind: 'bug',
      message: 'No responde',
      contact_allowed: 'true',
      page: '/collection',
      app_version: '2027-01-01T10:00',
    })
    expect((screenshot as File).name).toBe('fallo.png')

    await user.click(screen.getByRole('button', { name: 'Enviar otra cosa' }))
    expect(screen.getByLabelText('¿Qué estabas haciendo y qué ha pasado?')).toHaveValue('')
  })

  it('lo demás no lleva datos del navegador, aunque antes se eligiera una captura', async () => {
    const user = userEvent.setup()
    renderPage({ pathname: '/feedback', state: { from: '/' } })
    await user.click(screen.getByRole('button', { name: 'Algo falla' }))
    await user.upload(
      screen.getByLabelText('Captura de pantalla'),
      new File(['x'], 'fallo.png', { type: 'image/png' })
    )
    await user.click(screen.getByRole('button', { name: 'Me falta algo' }))
    expect(screen.queryByText('fallo.png')).not.toBeInTheDocument()
    await user.type(screen.getByLabelText('¿Qué te gustaría poder hacer?'), 'Letterboxd')
    // El permiso para escribir lo da la persona: la casilla empieza sin marcar.
    expect(screen.getByRole('checkbox', { name: /Podéis escribirme/ })).not.toBeChecked()
    await user.click(screen.getByRole('button', { name: 'Enviar' }))
    await waitFor(() => expect(mockPost).toHaveBeenCalled())
    expect(sent()).toEqual({ kind: 'missing', message: 'Letterboxd', contact_allowed: 'false' })
  })

  it('no envía un mensaje vacío ni una captura que no es imagen, y cuenta por qué falla', async () => {
    const user = userEvent.setup()
    mockPost.mockRejectedValue(httpError(429, 'Has llegado al límite de 10 mensajes'))
    renderPage({ pathname: '/feedback', search: '?tipo=fallo' })
    await user.click(screen.getByRole('button', { name: 'Enviar' }))
    expect(mockPost).not.toHaveBeenCalled()
    fireEvent.change(screen.getByLabelText('Captura de pantalla'), {
      target: { files: [new File(['x'], 'nota.pdf', { type: 'application/pdf' })] },
    })
    expect(screen.queryByText('nota.pdf')).not.toBeInTheDocument()

    const field = screen.getByLabelText('¿Qué estabas haciendo y qué ha pasado?')
    await user.type(field, 'Hola')
    await user.click(screen.getByRole('button', { name: 'Enviar' }))
    expect(await screen.findByText('Has llegado al límite de 10 mensajes')).toBeInTheDocument()
    expect(field).toHaveValue('Hola')
  })
})
